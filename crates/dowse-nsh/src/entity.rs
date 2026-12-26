//! The app's state outside any view: entities that own a value, tell those
//! who watch them when it changes, and run tasks that end with them.
//!
//! nsh's signals belong to the view that made them. Repositories, tasks and
//! windows outlive views and call into each other, so they are entities. A
//! binding that reads one ([`Entity::read`], [`Entity::get`]) runs again
//! when the entity notifies. The names follow GPUI's, so the state modules
//! stay comparable with the GPUI edition's while both exist.

use std::any::{Any, TypeId};
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::task::Poll;
use std::time::Duration;

use nsh_core::prelude::{
    Owner, Signal, SignalEquals, Spawned, batch, blocking, signal_with, spawn,
};

type Effect = Box<dyn FnOnce(&mut App)>;

#[derive(Default)]
struct Runtime {
    /// Updates in progress. Effects run when the outermost ends, so what
    /// they call can read whatever that update changed.
    depth: Cell<usize>,
    effects: RefCell<VecDeque<Effect>>,
    globals: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
}

thread_local! {
    static RUNTIME: Runtime = Runtime::default();
}

/// Access to the app's entities and globals, on the engine's thread. Holding
/// what was read from it keeps it borrowed, so the compiler refuses an
/// update while something is being read.
pub struct App(());

/// Do something to the app from a view: an event handler or a timer.
pub fn act<R>(f: impl FnOnce(&mut App) -> R) -> R {
    batch(|| App(()).enter(f))
}

/// Read the app in a view's binding.
pub fn look<R>(f: impl FnOnce(&App) -> R) -> R {
    f(&App(()))
}

impl App {
    fn enter<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        RUNTIME.with(|runtime| runtime.depth.set(runtime.depth.get() + 1));
        let result = f(self);
        let outermost = RUNTIME.with(|runtime| runtime.depth.get() == 1);
        if outermost {
            while let Some(effect) =
                RUNTIME.with(|runtime| runtime.effects.borrow_mut().pop_front())
            {
                effect(self);
            }
        }
        RUNTIME.with(|runtime| runtime.depth.set(runtime.depth.get() - 1));
        result
    }

    /// Run `f` once the current update is over.
    pub fn defer(&mut self, f: impl FnOnce(&mut App) + 'static) {
        RUNTIME.with(|runtime| runtime.effects.borrow_mut().push_back(Box::new(f)));
        self.enter(|_| ());
    }

    #[allow(
        clippy::new_ret_no_self,
        reason = "it makes an entity, as cx.new does in GPUI"
    )]
    pub fn new<T: 'static>(&mut self, build: impl FnOnce(&mut Context<T>) -> T) -> Entity<T> {
        self.enter(|app| {
            let inner = Rc::new_cyclic(|weak: &Weak<Inner<T>>| {
                let mut cx = Context {
                    app: App(()),
                    entity: WeakEntity(weak.clone()),
                    _borrow: PhantomData,
                };
                let value = build(&mut cx);
                Inner {
                    value: RefCell::new(value),
                    version: Owner::detached().run(|| signal_with(0, SignalEquals::Never)),
                    notified: Cell::new(false),
                    next_listener: Cell::new(0),
                    listeners: RefCell::default(),
                }
            });
            // What `build` asked to follow could not attach yet.
            let _ = app;
            Entity(inner)
        })
    }

    pub fn set_global<T: 'static>(&mut self, value: T) {
        RUNTIME.with(|runtime| {
            runtime
                .globals
                .borrow_mut()
                .insert(TypeId::of::<T>(), Rc::new(RefCell::new(value)))
        });
    }

    fn global_cell<T: 'static>(&self) -> Option<Rc<RefCell<T>>> {
        RUNTIME
            .with(|runtime| runtime.globals.borrow().get(&TypeId::of::<T>()).cloned())
            .and_then(|global| global.downcast::<RefCell<T>>().ok())
    }

    pub fn has_global<T: 'static>(&self) -> bool {
        self.global_cell::<T>().is_some()
    }

    /// `f` of the global `T`, which must have been set.
    pub fn global<T: 'static, R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let cell = self.global_cell::<T>().expect("the global was set");
        f(&cell.borrow())
    }

    /// `f` of the global `T`, which it may change. It cannot reach the app
    /// meanwhile, so nothing reads the global halfway through a change.
    pub fn global_mut<T: 'static, R>(&mut self, f: impl FnOnce(&mut T) -> R) -> R {
        let cell = self.global_cell::<T>().expect("the global was set");
        f(&mut cell.borrow_mut())
    }

    /// Run `task` on the engine's thread until it ends or its [`Task`] is
    /// dropped.
    pub fn spawn<R: 'static>(
        &mut self,
        task: impl AsyncFnOnce(&mut AsyncApp) -> R + 'static,
    ) -> Task<R> {
        Task::run(async move { task(&mut AsyncApp(())).await })
    }

    /// Run `work`, which blocks, on another thread.
    pub fn background_spawn<R: Send + 'static>(
        &self,
        work: impl FnOnce() -> R + Send + 'static,
    ) -> Background<R> {
        Background::new(work)
    }
}

/// [`App`] in a task, which can only touch it between awaits.
pub struct AsyncApp(());

impl AsyncApp {
    pub fn update<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        act(f)
    }

    pub fn background_spawn<R: Send + 'static>(
        &self,
        work: impl FnOnce() -> R + Send + 'static,
    ) -> Background<R> {
        Background::new(work)
    }

    pub async fn timer(&self, delay: Duration) {
        nsh_core::prelude::timer(delay).await;
    }
}

/// Blocking work on another thread. It goes on when this is dropped.
pub struct Background<R>(Pin<Box<dyn Future<Output = R>>>);

impl<R: Send + 'static> Background<R> {
    fn new(work: impl FnOnce() -> R + Send + 'static) -> Self {
        let running = blocking(work);
        Self(Box::pin(async move {
            running
                .await
                .unwrap_or_else(|error| match error.try_into_panic() {
                    Ok(panic) => std::panic::resume_unwind(panic),
                    Err(error) => panic!("background work ended early: {error}"),
                })
        }))
    }

    pub fn detach(self) {}
}

impl<R> Future for Background<R> {
    type Output = R;

    fn poll(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<R> {
        self.0.as_mut().poll(cx)
    }
}

/// A task on the engine's thread, cancelled when this is dropped.
pub struct Task<R>(TaskState<R>);

enum TaskState<R> {
    Ready(Option<R>),
    Running(Option<Spawned<R>>),
}

// Neither state is self-referential.
impl<R> Unpin for Task<R> {}

impl<R: 'static> Task<R> {
    /// A task that has already finished with `value`.
    pub fn ready(value: R) -> Self {
        Self(TaskState::Ready(Some(value)))
    }

    fn run(future: impl Future<Output = R> + 'static) -> Self {
        // Without an owner: a handler's view may go before the task ends.
        let spawned = Owner::detached().run(|| spawn(future));
        Self(TaskState::Running(Some(spawned)))
    }
}

impl<R> Task<R> {
    /// Let it run to its end.
    pub fn detach(mut self) {
        if let TaskState::Running(spawned) = &mut self.0 {
            spawned.take();
        }
    }
}

impl<R> Drop for Task<R> {
    fn drop(&mut self) {
        if let TaskState::Running(spawned) = &mut self.0
            && let Some(spawned) = spawned.take()
        {
            spawned.cancel();
        }
    }
}

impl<R> Future for Task<R> {
    type Output = R;

    fn poll(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<R> {
        match &mut self.0 {
            TaskState::Ready(value) => Poll::Ready(value.take().expect("a task is awaited once")),
            TaskState::Running(spawned) => {
                Pin::new(spawned.as_mut().expect("a detached task is not awaited")).poll(cx)
            }
        }
    }
}

/// What a listener is told: `None` when the entity notified, else the event
/// it emitted.
type Listener = Rc<dyn Fn(Option<&dyn Any>, &mut App)>;
struct Inner<T: 'static> {
    value: RefCell<T>,
    /// Bindings that read the value subscribe to this.
    version: Signal<u64>,
    /// A notification waits for the update to end.
    notified: Cell<bool>,
    next_listener: Cell<u64>,
    listeners: RefCell<Vec<(u64, Listener)>>,
}

/// A shared value that lives as long as someone holds it.
pub struct Entity<T: 'static>(Rc<Inner<T>>);

impl<T> Clone for Entity<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> PartialEq for Entity<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<T: 'static> Entity<T> {
    pub fn downgrade(&self) -> WeakEntity<T> {
        WeakEntity(Rc::downgrade(&self.0))
    }

    /// The value. In a binding, the binding runs again when it changes.
    pub fn read<'a>(&'a self, _: &'a App) -> Ref<'a, T> {
        self.0.version.with(|_| ());
        self.0.value.borrow()
    }

    /// `f` of the value, for a view's binding.
    pub fn get<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.0.version.with(|_| ());
        f(&self.0.value.borrow())
    }

    pub fn update<R>(&self, cx: &mut App, f: impl FnOnce(&mut T, &mut Context<T>) -> R) -> R {
        cx.enter(|_| {
            let mut value: RefMut<'_, T> = self.0.value.borrow_mut();
            let mut cx = Context {
                app: App(()),
                entity: self.downgrade(),
                _borrow: PhantomData,
            };
            f(&mut value, &mut cx)
        })
    }

    /// [`Self::update`] from a view's event handler.
    pub fn act<R>(&self, f: impl FnOnce(&mut T, &mut Context<T>) -> R) -> R {
        act(|cx| self.update(cx, f))
    }

    fn listen(&self, listener: Listener) -> Subscription {
        let id = self.0.next_listener.get();
        self.0.next_listener.set(id + 1);
        self.0.listeners.borrow_mut().push((id, listener));
        let entity = Rc::downgrade(&self.0);
        Subscription(Some(Box::new(move || {
            if let Some(inner) = entity.upgrade() {
                inner
                    .listeners
                    .borrow_mut()
                    .retain(|(other, _)| *other != id);
            }
        })))
    }

    fn tell(&self, event: Option<&dyn Any>, cx: &mut App) {
        let listeners: Vec<Listener> = self
            .0
            .listeners
            .borrow()
            .iter()
            .map(|(_, listener)| listener.clone())
            .collect();
        for listener in listeners {
            listener(event, cx);
        }
    }
}

pub struct WeakEntity<T: 'static>(Weak<Inner<T>>);

impl<T> Clone for WeakEntity<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

/// The entity is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Released;

impl<T: 'static> WeakEntity<T> {
    pub fn upgrade(&self) -> Option<Entity<T>> {
        self.0.upgrade().map(Entity)
    }

    pub fn update<R>(
        &self,
        cx: &mut impl Updates,
        f: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> Result<R, Released> {
        let entity = self.upgrade().ok_or(Released)?;
        Ok(cx.with_app(|cx| entity.update(cx, f)))
    }
}

/// [`App`] or [`AsyncApp`]: what an entity can be updated through.
pub trait Updates {
    fn with_app<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R;
}

impl Updates for App {
    fn with_app<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        f(self)
    }
}

impl<T: 'static> Updates for Context<'_, T> {
    fn with_app<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        f(self)
    }
}

impl Updates for AsyncApp {
    fn with_app<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        act(f)
    }
}

/// [`App`] while the entity `T` is being updated.
pub struct Context<'a, T: 'static> {
    app: App,
    entity: WeakEntity<T>,
    _borrow: PhantomData<&'a mut T>,
}

impl<T: 'static> Deref for Context<'_, T> {
    type Target = App;

    fn deref(&self) -> &App {
        &self.app
    }
}

impl<T: 'static> DerefMut for Context<'_, T> {
    fn deref_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

impl<T: 'static> Context<'_, T> {
    pub fn weak_entity(&self) -> WeakEntity<T> {
        self.entity.clone()
    }

    /// Say that the value changed, once the current update is over.
    pub fn notify(&mut self) {
        let Some(entity) = self.entity.upgrade() else {
            return;
        };
        if entity.0.notified.replace(true) {
            return;
        }
        self.app.defer(move |cx| {
            entity.0.notified.set(false);
            entity.0.version.update(|version| *version += 1);
            entity.tell(None, cx);
        });
    }

    /// Tell subscribers of `event`, once the current update is over.
    pub fn emit(&mut self, event: impl Any) {
        let Some(entity) = self.entity.upgrade() else {
            return;
        };
        self.app
            .defer(move |cx| entity.tell(Some(&event as &dyn Any), cx));
    }

    /// Call `f` whenever `other` notifies.
    pub fn observe<U: 'static>(
        &mut self,
        other: &Entity<U>,
        f: impl Fn(&mut T, &mut Context<T>) + 'static,
    ) -> Subscription {
        let this = self.weak_entity();
        other.listen(Rc::new(move |event, cx| {
            if event.is_none() {
                this.update(cx, |this, cx| f(this, cx)).ok();
            }
        }))
    }

    /// Call `f` with every `E` that `other` emits.
    pub fn subscribe<U: 'static, E: 'static>(
        &mut self,
        other: &Entity<U>,
        f: impl Fn(&mut T, &E, &mut Context<T>) + 'static,
    ) -> Subscription {
        let this = self.weak_entity();
        other.listen(Rc::new(move |event, cx| {
            if let Some(event) = event.and_then(|event| event.downcast_ref::<E>()) {
                this.update(cx, |this, cx| f(this, event, cx)).ok();
            }
        }))
    }

    /// Run `task` until it ends or its [`Task`] is dropped.
    pub fn spawn<R: 'static>(
        &mut self,
        task: impl AsyncFnOnce(WeakEntity<T>, &mut AsyncApp) -> R + 'static,
    ) -> Task<R> {
        let this = self.weak_entity();
        Task::run(async move { task(this, &mut AsyncApp(())).await })
    }
}

/// Keeps a listener attached until dropped.
#[must_use = "the listener goes when its subscription is dropped"]
pub struct Subscription(Option<Box<dyn FnOnce()>>);

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(remove) = self.0.take() {
            remove();
        }
    }
}
