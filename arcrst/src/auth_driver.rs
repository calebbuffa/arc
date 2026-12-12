use crate::{
    Error,
    auth::{Authentication, AuthenticationFuture, RequestAuthenticator, Token},
    client::{HttpBody, HttpMethod, HttpRequest, RestTransport},
};
use arcauth::provider::{self, Authenticator, Completion, Configuration};
use futures_util::task::{ArcWake, waker};
use std::{
    future::{Future, poll_fn},
    pin::Pin,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
    task::{Context, Poll, Waker},
};

type ResponseFuture =
    Pin<Box<dyn Future<Output = Result<provider::HttpResponse, provider::Error>> + Send>>;

struct Job {
    future: ResponseFuture,
    completion: Completion<provider::HttpResponse>,
}

#[derive(Default)]
struct Pending {
    active: usize,
    jobs: Vec<Job>,
}

struct Driver {
    transport: Arc<dyn RestTransport>,
    pending: Mutex<Pending>,
    waiters: Mutex<Vec<Weak<Waiter>>>,
    wake_generation: AtomicU64,
}

struct Waiter {
    driver: Arc<Driver>,
    waker: Mutex<Option<Waker>>,
}

impl Drop for Waiter {
    fn drop(&mut self) {
        let jobs = {
            let mut pending = self
                .driver
                .pending
                .lock()
                .expect("authentication driver poisoned");
            pending.active -= 1;
            if pending.active == 0 {
                std::mem::take(&mut pending.jobs)
            } else {
                Vec::new()
            }
        };
        for job in jobs {
            (job.completion)(Err(provider::Error::new(
                "authentication request cancelled",
            )));
        }
    }
}

impl ArcWake for Driver {
    fn wake_by_ref(driver: &Arc<Self>) {
        driver.notify();
    }
}

impl Driver {
    fn new(transport: Arc<dyn RestTransport>) -> Arc<Self> {
        Arc::new(Self {
            transport,
            pending: Mutex::new(Pending::default()),
            waiters: Mutex::new(Vec::new()),
            wake_generation: AtomicU64::new(0),
        })
    }

    async fn drive<T: Send + 'static>(
        self: &Arc<Self>,
        start: impl FnOnce(Completion<T>),
    ) -> Result<T, Error> {
        let waiter = self.subscribe();
        let (sender, mut receiver) = futures_channel::oneshot::channel();
        start(Box::new(move |result| {
            let _ = sender.send(result);
        }));
        poll_fn(|cx| {
            *waiter.waker.lock().expect("authentication waiter poisoned") =
                Some(cx.waker().clone());
            self.poll_jobs();
            Pin::new(&mut receiver).poll(cx)
        })
        .await
        .map_err(|_| Error::Transport("authentication completion was dropped".into()))?
        .map_err(Error::from)
    }

    fn notify(&self) {
        self.wake_generation.fetch_add(1, Ordering::SeqCst);
        let waiters = {
            let mut waiters = self
                .waiters
                .lock()
                .expect("authentication waiters poisoned");
            let live = waiters.iter().filter_map(Weak::upgrade).collect::<Vec<_>>();
            waiters.retain(|waiter| waiter.strong_count() != 0);
            live
        };
        for waiter in waiters {
            let waker = waiter
                .waker
                .lock()
                .expect("authentication waiter poisoned")
                .clone();
            if let Some(waker) = waker {
                waker.wake();
            }
        }
    }

    fn subscribe(self: &Arc<Self>) -> Arc<Waiter> {
        self.pending
            .lock()
            .expect("authentication driver poisoned")
            .active += 1;
        let waiter = Arc::new(Waiter {
            driver: self.clone(),
            waker: Mutex::new(None),
        });
        self.waiters
            .lock()
            .expect("authentication waiters poisoned")
            .push(Arc::downgrade(&waiter));
        waiter
    }

    fn poll_jobs(self: &Arc<Self>) {
        let jobs = {
            let mut pending = self.pending.lock().expect("authentication driver poisoned");
            std::mem::take(&mut pending.jobs)
        };
        let wake = waker(self.clone());
        let mut cx = Context::from_waker(&wake);
        for mut job in jobs {
            let before = self.wake_generation.load(Ordering::SeqCst);
            match job.future.as_mut().poll(&mut cx) {
                Poll::Ready(result) => (job.completion)(result),
                Poll::Pending => {
                    let mut pending = self.pending.lock().expect("authentication driver poisoned");
                    if pending.active == 0 {
                        drop(pending);
                        (job.completion)(Err(provider::Error::new(
                            "authentication request cancelled",
                        )));
                    } else {
                        pending.jobs.push(job);
                        drop(pending);
                        if self.wake_generation.load(Ordering::SeqCst) != before {
                            self.notify();
                        }
                    }
                }
            }
        }
    }
}

impl provider::Transport for Driver {
    fn post(&self, request: provider::HttpRequest, completion: Completion<provider::HttpResponse>) {
        let transport = self.transport.clone();
        let future: ResponseFuture = Box::pin(async move {
            let request = HttpRequest {
                method: HttpMethod::Post,
                uri: request.url,
                headers: request.headers,
                body: HttpBody::Bytes {
                    bytes: Arc::from(request.body.into_bytes()),
                    content_type: None,
                },
            };
            let response = transport
                .send_authentication(request)
                .await
                .map_err(|_| provider::Error::new("authentication transport failed"))?;
            let body = std::str::from_utf8(&response.body)
                .map_err(|_| provider::Error::new("authentication response is not valid UTF-8"))?;
            Ok(provider::HttpResponse {
                status: response.status,
                body: body.to_owned(),
            })
        });
        let mut pending = self.pending.lock().expect("authentication driver poisoned");
        if pending.active == 0 {
            drop(pending);
            completion(Err(provider::Error::new(
                "authentication request cancelled",
            )));
            return;
        }
        pending.jobs.push(Job { future, completion });
        drop(pending);
        self.notify();
    }
}

pub(crate) async fn exchange<T: Send + 'static>(
    transport: Arc<dyn RestTransport>,
    start: impl FnOnce(&Arc<dyn provider::Transport>, Completion<T>),
) -> Result<T, Error> {
    let driver = Driver::new(transport);
    let provider_transport: Arc<dyn provider::Transport> = driver.clone();
    driver
        .drive(|completion| start(&provider_transport, completion))
        .await
}

/// Drives an arcauth provider with the same asynchronous REST transport as arcrst.
pub struct SharedAuthenticator {
    provider: Authenticator,
    driver: Arc<Driver>,
}

impl SharedAuthenticator {
    pub fn new(config: Configuration, transport: Arc<dyn RestTransport>) -> Result<Self, Error> {
        let driver = Driver::new(transport);
        let provider = Authenticator::new(config, Some(driver.clone()))?;
        Ok(Self { provider, driver })
    }

    /// Configure shared provider capabilities such as interactive login recovery.
    pub fn provider(&self) -> &Authenticator {
        &self.provider
    }
}

impl RequestAuthenticator for SharedAuthenticator {
    fn authenticate(&self) -> AuthenticationFuture<'_> {
        Box::pin(async { Err(Error::InvalidRequest("arcauth requires the target URL")) })
    }

    fn authenticate_for<'a>(&'a self, target: &'a str) -> AuthenticationFuture<'a> {
        Box::pin(async move {
            let result = self
                .driver
                .drive(|completion| {
                    self.provider.authenticate(target, completion);
                })
                .await?;
            Ok(result.map_or(Authentication::None, |token| {
                Authentication::Token(Token::from_shared(token))
            }))
        })
    }

    fn invalidate(&self, auth: &Authentication) -> bool {
        if let Authentication::Token(token) = auth {
            self.provider.invalidate(token.value());
            true
        } else {
            false
        }
    }
}
