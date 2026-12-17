//! The channels of Redis this process listens on for its clients of web socket events (`redisInternalSub`,
//! `allChannelEvents`) : every registration of a client is a key of Redis, and the process which an API is called
//! on publishes on that key what the client is told ([`super::notify`]), whichever process holds the client.
//!
//! One connection subscribes to them all, and is made again when it breaks, with the channels it had : they are
//! subscribed a few hundred at a time, and the registrations of this process are written to Redis again, which may
//! have lost them when it went.

use std::collections::hash_map::Entry;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use bson::oid::ObjectId;
use bson::{Bson, doc};
use futures_util::StreamExt as _;

use crate::app::App;

use super::server::Client;

/// What a channel says to make its client forget the registration (`____change_8967563____`).
const UNREGISTER: &str = r#"{"type":"UNREGISTER"}"#;
/// The most channels named in one command of Redis.
const AT_ONCE: usize = 500;
/// How long a registration waits for the connection which listens, while it is being made.
const CONNECT_PATIENCE: Duration = Duration::from_secs(3);

/// A registration of a client which listens on a channel : twenty four bytes, for a server keeps one for every
/// registration of every client. What else is to be known of the registration (the event of WebSocket Events its
/// deliveries are logged under, its account) is asked of the client.
#[derive(Debug, Clone)]
pub(crate) struct Listener {
    /// The client.
    pub client: Weak<Client>,
    /// The id of the registration, as the client was told it.
    pub event: ObjectId,
    /// Whether its deliveries are logged : it registered for an event of an API or of WebSocket Events.
    pub logged: bool,
}

impl Listener {
    /// Whether it is the registration `other` is : the same one of the same client.
    fn is(&self, other: &Self) -> bool {
        self.event == other.event && Weak::ptr_eq(&self.client, &other.client)
    }
}

/// The listeners of a channel : one, as nearly every channel has (a channel is the key of one registration), or
/// several (a tab of the panel which registered twice). A message on a channel reads them as they were when it
/// came, without holding the channels meanwhile.
#[derive(Debug, Clone)]
pub(crate) enum Listeners {
    One(Listener),
    Many(Arc<Vec<Listener>>),
}

impl Listeners {
    pub(crate) fn iter(&self) -> std::slice::Iter<'_, Listener> {
        match self {
            Self::One(listener) => std::slice::from_ref(listener).iter(),
            Self::Many(listeners) => listeners.iter(),
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.iter().len()
    }
}

/// The channels of this process, and the connection which listens on them.
#[derive(Default)]
pub struct Hub {
    /// The subscribing side of the connection, while there is one. Held while channels are added, so that the
    /// connection made again subscribes to every one of them.
    /// Redis is asked with a copy of it, not while it is held : the registrations of many clients go to it
    /// together, not one round trip after the other.
    sink: tokio::sync::Mutex<Option<redis::aio::PubSubSink>>,
    /// How many connections were made : a subscription which failed on one is not taken back once there is another,
    /// which subscribed every channel.
    connection: AtomicU64,
    /// The listeners of each channel, by its name : the key of a registration, the same text the registration
    /// keeps.
    listeners: parking_lot::Mutex<crate::FastMap<Arc<str>, Listeners>>,
    started: AtomicBool,
    /// Told when the connection which listens is there.
    connected: tokio::sync::Notify,
}

impl std::fmt::Debug for Hub {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Hub").field("channels", &self.listeners.lock().len()).finish_non_exhaustive()
    }
}

impl Hub {
    /// Listens on channels for registrations : Redis is told of them together. The listeners are there at once,
    /// before Redis confirmed the subscriptions : a removal made before that finds them.
    pub(crate) async fn listen_all(&self, app: &Arc<App>, listeners: Vec<(Arc<str>, Listener)>) {
        if listeners.is_empty() {
            return;
        }
        self.start(app);
        let held = self.sink.lock().await;
        let added = listeners.clone();
        self.add(listeners);
        // Without a connection the channels are subscribed when it is made : the registration waits for it a
        // moment, so that its client is not told it is registered before anything can reach it.
        let Some(mut sink) = held.clone() else {
            let connected = self.connected.notified();
            tokio::pin!(connected);
            connected.as_mut().enable();
            drop(held);
            let _ = tokio::time::timeout(CONNECT_PATIENCE, connected).await;
            return;
        };
        // The listeners are there before the connection is let go : one made after now subscribes them too.
        let connection = self.connection.load(Ordering::SeqCst);
        drop(held);
        let mut failed: Vec<&(Arc<str>, Listener)> = Vec::new();
        for part in added.chunks(AT_ONCE) {
            let channels: Vec<&str> = part.iter().map(|(channel, _)| &**channel).collect();
            if let Err(error) = sink.subscribe(channels.as_slice()).await {
                tracing::error!(%error, "channels of a client of web socket events could not be subscribed");
                failed.extend(part);
            }
        }
        if !failed.is_empty() {
            // Held, so that no connection is made meanwhile.
            let _held = self.sink.lock().await;
            if self.connection.load(Ordering::SeqCst) == connection {
                for (channel, listener) in failed {
                    self.remove(channel, listener);
                }
            }
        }
    }

    /// Keeps listeners, each under its channel.
    fn add(&self, listeners: Vec<(Arc<str>, Listener)>) {
        let mut kept = self.listeners.lock();
        for (channel, listener) in listeners {
            match kept.entry(channel) {
                Entry::Vacant(first) => {
                    first.insert(Listeners::One(listener));
                }
                Entry::Occupied(mut known) => match known.get_mut() {
                    Listeners::One(first) => {
                        let both = vec![first.clone(), listener];
                        *known.get_mut() = Listeners::Many(Arc::new(both));
                    }
                    // What is being told to them at this moment keeps the ones it read : they are copied.
                    Listeners::Many(listeners) => Arc::make_mut(listeners).push(listener),
                },
            }
        }
    }

    /// The listeners of a channel, as they are now.
    fn listeners_of(&self, channel: &str) -> Option<Listeners> {
        self.listeners.lock().get(channel).cloned()
    }

    /// The connection which listens, while there is one : a copy of it, which asks Redis without holding it.
    async fn sink(&self) -> Option<redis::aio::PubSubSink> {
        self.sink.lock().await.clone()
    }

    /// Stops listening on channels, for every listener of them : Redis is told of them together.
    pub(crate) async fn forget_all(&self, channels: &[&str]) {
        if channels.is_empty() {
            return;
        }
        self.leave_all(channels);
        // A connection made meanwhile does not subscribe them : they are not listened to any more.
        if let Some(mut sink) = self.sink().await {
            for part in channels.chunks(AT_ONCE) {
                let _ = sink.unsubscribe(part).await;
            }
        }
    }

    /// Forgets the listeners of channels without a word to Redis : for a process which stops, whose connection to
    /// Redis goes with it, and with it every channel it listened on.
    pub(crate) fn leave_all(&self, channels: &[&str]) {
        let mut listeners = self.listeners.lock();
        for channel in channels {
            listeners.remove(*channel);
        }
    }

    /// How many channels are listened to.
    #[must_use]
    pub fn channels(&self) -> usize {
        self.listeners.lock().len()
    }

    /// Whether this process listens on a channel whose name begins with `prefix` : a client connected here registered
    /// under it. Every channel is looked at : for a question asked now and then, not for each call.
    #[must_use]
    pub fn listens_under(&self, prefix: &str) -> bool {
        self.listeners.lock().keys().any(|channel| channel.starts_with(prefix))
    }

    /// Whether the connection which listens is there : what is published now reaches the clients of this process.
    pub async fn is_listening(&self) -> bool {
        self.sink.lock().await.is_some()
    }

    /// Takes one listener off its channel : the channel stays while it has another.
    fn remove(&self, channel: &str, listener: &Listener) {
        let mut listeners = self.listeners.lock();
        let left = match listeners.get_mut(channel) {
            None => return,
            Some(Listeners::One(only)) => {
                if !only.is(listener) {
                    return;
                }
                None
            }
            Some(Listeners::Many(several)) => {
                if !several.iter().any(|known| known.is(listener)) {
                    return;
                }
                let mut left: Vec<Listener> = several.iter().filter(|known| !known.is(listener)).cloned().collect();
                match left.len() {
                    0 => None,
                    1 => left.pop().map(Listeners::One),
                    _ => Some(Listeners::Many(Arc::new(left))),
                }
            }
        };
        match (left, listeners.get_mut(channel)) {
            (Some(left), Some(kept)) => *kept = left,
            _ => {
                listeners.remove(channel);
            }
        }
    }

    /// Whether a channel is listened to by this process : its client is connected here.
    #[cfg(test)]
    fn listens_on(&self, channel: &str) -> bool {
        self.listeners.lock().contains_key(channel)
    }

    /// Starts the connection which listens, once.
    fn start(&self, app: &Arc<App>) {
        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }
        let state = Arc::downgrade(app);
        // Whether the channels were listened to before : also by the work which went before this one, when a panic
        // ended it.
        let again = Arc::new(AtomicBool::new(false));
        // Work of the process : were it gone after a panic, no client of this process would be told an event again,
        // and nothing would say so.
        crate::background::forever("the channels of the clients of web socket events", move || {
            let (state, again) = (state.clone(), Arc::clone(&again));
            async move {
                loop {
                    let Some(app) = state.upgrade() else { return };
                    let Some(pubsub) = app.events.pubsub().await else {
                        drop(app);
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue;
                    };
                    let (mut sink, mut stream) = pubsub.split();
                    {
                        let mut kept = app.ws_hub.sink.lock().await;
                        let channels: Vec<Arc<str>> = app.ws_hub.listeners.lock().keys().cloned().collect();
                        for part in channels.chunks(AT_ONCE) {
                            let part: Vec<&str> = part.iter().map(|channel| &**channel).collect();
                            if let Err(error) = sink.subscribe(part.as_slice()).await {
                                tracing::warn!(%error, "channels of clients of web socket events could not be subscribed again");
                            }
                        }
                        *kept = Some(sink);
                        // Counted while the connection is still held : who holds it to look at the count (the
                        // listeners which failed on an older connection) sees the two change together.
                        app.ws_hub.connection.fetch_add(1, Ordering::SeqCst);
                    }
                    app.ws_hub.connected.notify_waiters();
                    // Redis went and came back : it may have come back without what it kept of the clients.
                    if again.swap(true, Ordering::Relaxed) {
                        super::server::keep_all(&app).await;
                    }
                    drop(app);
                    while let Some(message) = stream.next().await {
                        let Some(app) = state.upgrade() else { return };
                        let channel = message.get_channel_name().to_owned();
                        let Ok(payload) = message.get_payload::<String>() else { continue };
                        heard(&app, &channel, payload).await;
                    }
                    let Some(app) = state.upgrade() else { return };
                    *app.ws_hub.sink.lock().await = None;
                    tracing::warn!("the channels of the clients of web socket events are listened to again");
                    drop(app);
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        });
    }
}

/// A message on a channel of a client, which came through Redis : the client is told it, or forgets its
/// registration. What is told is left to the task of the socket of each client : one task reads what every other
/// server publishes, and the sockets are written by as many tasks as there are.
async fn heard(app: &Arc<App>, channel: &str, payload: String) {
    let Some(listeners) = app.ws_hub.listeners_of(channel) else { return };
    if payload == UNREGISTER {
        // The event was removed : the channel is not listened to any more.
        let hub_app = Arc::clone(app);
        let unsubscribed = channel.to_owned();
        tokio::spawn(async move {
            if let Some(mut sink) = hub_app.ws_hub.sink().await {
                let _ = sink.unsubscribe(&unsubscribed).await;
            }
        });
        for listener in listeners.iter() {
            if let Some(client) = listener.client.upgrade() {
                client
                    .send_document(&doc! { "type": "UNREGISTER", "response": { "eventId": listener.event.to_hex() } });
            }
        }
        return;
    }
    if let Some(told) = told(&listeners, payload, false) {
        let app = Arc::clone(app);
        app.clone()
            .background
            .spawn(async move { log_deliveries(&app, &told.logged, told.message(), told.started).await });
    }
}

/// What a message which was told leaves to be logged.
struct Told {
    /// The account and the event of each delivery which is logged.
    logged: Vec<(ObjectId, ObjectId)>,
    text: bytes::Bytes,
    started: i64,
}

impl Told {
    fn message(&self) -> String {
        String::from_utf8_lossy(&self.text).into_owned()
    }
}

/// Tells the listeners of a channel a message, one copy of it for all of them : written to their sockets here and
/// now (`now`), or left to the tasks of their sockets. Gives what is to be logged of it, when something is.
fn told(listeners: &Listeners, payload: String, now: bool) -> Option<Told> {
    // Delivery is what the execution time of a web socket event means : the message given to its clients.
    let started = crate::instance::now_millis();
    let shared = bytes::Bytes::from(payload);
    let mut logged: Vec<(ObjectId, ObjectId)> = Vec::new();
    for listener in listeners.iter() {
        let Some(client) = listener.client.upgrade() else { continue };
        // Written now, or left to the task of its socket.
        client.notify(&shared, now);
        if listener.logged
            && let Some(delivery) = client.delivery_of(listener.event)
        {
            logged.push(delivery);
        }
    }
    (!logged.is_empty()).then_some(Told { logged, text: shared, started })
}

/// Messages for clients of this process, told without a word to Redis : each is written to the socket of its
/// client here and now, so who tells is as fast as the sockets are, and no faster. What is on a channel nobody of
/// this process listens on is given back : its client is connected to another server, which Redis tells.
pub(crate) fn told_here(app: &Arc<App>, messages: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut elsewhere = Vec::new();
    let mut logged: Vec<Told> = Vec::new();
    for (channel, message) in messages {
        match app.ws_hub.listeners_of(&channel) {
            Some(listeners) => logged.extend(told(&listeners, message, true)),
            None => elsewhere.push((channel, message)),
        }
    }
    // The deliveries of all of them are logged behind them, in one go.
    if !logged.is_empty() {
        let app = Arc::clone(app);
        app.clone().background.spawn(async move {
            for told in logged {
                log_deliveries(&app, &told.logged, told.message(), told.started).await;
            }
        });
    }
    elsewhere
}

/// The logs and the counters of the deliveries of one message (`saveLog`, `recordApiHit` of `WEB_SOCKET_EVENT`) :
/// each event is looked up once, however many of its clients were told.
async fn log_deliveries(app: &Arc<App>, deliveries: &[(ObjectId, ObjectId)], message: String, started: i64) {
    let envelope = doc! { "success": true, "statusCode": 200, "data": message };
    let mut names = Names::default();
    for (user, event) in deliveries {
        let (user, id) = (*user, Bson::ObjectId(*event));
        let Some(name) = names.of(user, &id, || name_of_event(app, user, &id)).await else { continue };
        crate::logs::finish_ws_event(app, user, name, started, &envelope).await;
    }
}

/// The names of the events of WebSocket Events looked up, by their account and their id : the clients of one
/// message are of a few events.
#[derive(Debug, Default)]
struct Names(Vec<(bson::oid::ObjectId, Bson, Option<String>)>);

impl Names {
    /// The name of an event : looked up with `look_up` the first time it is asked for.
    async fn of<F, Found>(&mut self, user: bson::oid::ObjectId, id: &Bson, look_up: F) -> Option<String>
    where
        F: FnOnce() -> Found,
        Found: Future<Output = Option<String>>,
    {
        if let Some((_, _, name)) = self.0.iter().find(|(of, known, _)| *of == user && known == id) {
            return name.clone();
        }
        let name = look_up().await;
        self.0.push((user, id.clone(), name.clone()));
        name
    }
}

/// The name of an event of WebSocket Events, as its deliveries are logged under.
async fn name_of_event(app: &Arc<App>, user: bson::oid::ObjectId, id: &Bson) -> Option<String> {
    let Ok(Some(event)) = app.find_one(crate::app::collection::WEB_SOCKET_EVENTS, doc! { "_id": id.clone() }).await
    else {
        return None;
    };
    super::server::id_of_event(app, &event, user).await
}

#[cfg(test)]
mod tests {
    use super::super::server::tests::{client_of, registers, sent};
    use super::super::server::{Frame, Kind};
    use super::*;

    /// A registration of a client of `kind`, which listens : the client keeps it, and the listener names it.
    fn listener(client: &Arc<Client>, kind: &str) -> Listener {
        let event = registers(client, kind, None);
        Listener { client: Arc::downgrade(client), event, logged: false }
    }

    fn listening(hub: &Hub, channel: &str, listener: &Listener) {
        hub.add(vec![(Arc::from(channel), listener.clone())]);
    }

    fn shared(text: &str) -> Frame {
        Frame::Shared(bytes::Bytes::from(text.to_owned()))
    }

    fn unregistered(listener: &Listener) -> Frame {
        Frame::Text(format!(r#"{{"type":"UNREGISTER","response":{{"eventId":"{}"}}}}"#, listener.event.to_hex()))
    }

    #[tokio::test]
    async fn what_a_channel_says_goes_to_the_clients_which_listen_on_it() {
        let (app, _root) = crate::testing::app().await;
        let (first, mut first_frames) = client_of(Kind::ApiUser, Vec::new());
        let (second, mut second_frames) = client_of(Kind::Browser, Vec::new());
        let (gone, gone_frames) = client_of(Kind::ApiUser, Vec::new());
        let of_first = listener(&first, "CUSTOM_WS_EVENTS");
        listening(&app.ws_hub, "channel-1", &of_first);
        listening(&app.ws_hub, "channel-1", &listener(&gone, "CUSTOM_APIS"));
        listening(&app.ws_hub, "channel-2", &listener(&second, "BROWSER_CLIENT_SYNC_EVENTS"));
        drop((gone, gone_frames));
        assert_eq!(app.ws_hub.channels(), 2);
        assert!(app.ws_hub.listens_on("channel-1") && !app.ws_hub.listens_on("channel-3"));
        assert!(!app.ws_hub.is_listening().await, "no connection was asked for");
        assert!(format!("{:?}", app.ws_hub).contains("channels: 2"));

        // A message is sent on as it is : to the clients of its channel, not to the ones of another, and a client
        // which is gone is passed over.
        let message = r#"{"type":"NOTIFICATION","response":{"eventId":"e1","eventData":{"a":1}}}"#;
        heard(&app, "channel-1", message.to_owned()).await;
        assert_eq!(sent(&mut first_frames), [shared(message)]);
        assert_eq!(sent(&mut second_frames), []);
        heard(&app, "channel-2", "anything, as it came".to_owned()).await;
        assert_eq!(sent(&mut second_frames), [shared("anything, as it came")]);
        heard(&app, "a channel nobody listens on", message.to_owned()).await;
        assert_eq!((sent(&mut first_frames), sent(&mut second_frames)), (vec![], vec![]));

        // The word which lets a registration go : the client is told which one.
        heard(&app, "channel-1", UNREGISTER.to_owned()).await;
        assert_eq!(sent(&mut first_frames), [unregistered(&of_first)]);
        // Only that very word : the same with a space is a message like any other.
        heard(&app, "channel-1", r#"{"type": "UNREGISTER"}"#.to_owned()).await;
        assert_eq!(sent(&mut first_frames), [shared(r#"{"type": "UNREGISTER"}"#)]);
        // The deliveries of the events of APIs are noted behind the answer : without an event to note, nothing is.
        app.background.wait_for_all().await;
    }

    #[tokio::test]
    async fn channels_are_left_one_listener_or_all_at_once() {
        let (app, _root) = crate::testing::app().await;
        let hub = &app.ws_hub;
        let (client, _frames) = client_of(Kind::ApiUser, Vec::new());
        let (other, _other_frames) = client_of(Kind::ApiUser, Vec::new());
        let first = listener(&client, "CUSTOM_APIS");
        let second = listener(&client, "CUSTOM_APIS");
        let third = listener(&other, "CUSTOM_APIS");
        for of_a in [&first, &second, &third] {
            listening(hub, "a", of_a);
        }
        listening(hub, "b", &listener(&client, "CUSTOM_APIS"));
        listening(hub, "c", &listener(&client, "CUSTOM_APIS"));
        let of = |channel: &str| hub.listeners_of(channel).map(|listeners| listeners.len());
        assert_eq!((hub.channels(), of("a"), of("b")), (3, Some(3), Some(1)));
        // A channel stays while it has a listener ; one which is taken off twice, or was never on it, changes
        // nothing. A registration is one of its client : the same id of another client is another one.
        hub.remove("a", &first);
        assert_eq!((hub.channels(), of("a")), (3, Some(2)));
        hub.remove("a", &first);
        hub.remove("a", &Listener { client: Arc::downgrade(&other), ..second.clone() });
        hub.remove("not there", &first);
        assert_eq!(of("a"), Some(2));
        hub.remove("a", &second);
        assert!(matches!(hub.listeners_of("a"), Some(Listeners::One(left)) if left.is(&third)));
        hub.remove("a", &second);
        assert_eq!(of("a"), Some(1));
        hub.remove("a", &third);
        assert_eq!((hub.channels(), of("a")), (2, None));
        // Leaving channels : the ones which are named, known or not.
        hub.forget_all(&[]).await;
        hub.forget_all(&["b", "not there"]).await;
        assert_eq!(hub.channels(), 1);
        hub.forget_all(&["c"]).await;
        assert_eq!(hub.channels(), 0);
        // No listener at all asks for no connection.
        hub.listen_all(&app, Vec::new()).await;
        assert!(!hub.started.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn the_clients_of_a_channel_share_one_copy_of_what_it_says() {
        let (app, _root) = crate::testing::app().await;
        let (first, mut first_frames) = client_of(Kind::ApiUser, Vec::new());
        let (second, mut second_frames) = client_of(Kind::ApiUser, Vec::new());
        let (of_first, of_second) =
            (listener(&first, "BROWSER_CLIENT_SYNC_EVENTS"), listener(&second, "BROWSER_CLIENT_SYNC_EVENTS"));
        listening(&app.ws_hub, "channel", &of_first);
        listening(&app.ws_hub, "channel", &of_second);
        heard(&app, "channel", r#"{"type":"NOTIFICATION"}"#.to_owned()).await;
        match (&sent(&mut first_frames)[..], &sent(&mut second_frames)[..]) {
            ([Frame::Shared(one)], [Frame::Shared(other)]) => {
                assert_eq!(one.as_ref(), br#"{"type":"NOTIFICATION"}"#);
                assert_eq!(one.as_ptr(), other.as_ptr(), "one copy for both");
            }
            told => panic!("not one shared message each : {told:?}"),
        }
        // The word which lets a registration go is told to every client of the channel, each its own.
        heard(&app, "channel", UNREGISTER.to_owned()).await;
        assert_eq!(sent(&mut first_frames), [unregistered(&of_first)]);
        assert_eq!(sent(&mut second_frames), [unregistered(&of_second)]);
    }

    #[tokio::test]
    async fn a_message_reads_the_listeners_as_they_were_while_they_change() {
        let (app, _root) = crate::testing::app().await;
        let hub = &app.ws_hub;
        let (client, _frames) = client_of(Kind::ApiUser, Vec::new());
        let first = listener(&client, "CUSTOM_APIS");
        listening(hub, "a", &first);
        // One listener, as nearly every channel has : it is kept by itself, with no list around it.
        let before = hub.listeners_of("a").expect("listeners");
        assert!(matches!(&before, Listeners::One(only) if only.is(&first)));
        // A channel nobody listens on has none.
        assert!(hub.listeners_of("b").is_none());
        // What is being told keeps the listeners it read : a registration or a removal meanwhile copies them.
        let second = listener(&client, "CUSTOM_APIS");
        listening(hub, "a", &second);
        assert_eq!(before.len(), 1);
        let both = hub.listeners_of("a").expect("listeners");
        assert_eq!(both.len(), 2);
        let third = listener(&client, "CUSTOM_APIS");
        listening(hub, "a", &third);
        assert_eq!((both.len(), hub.listeners_of("a").expect("listeners").len()), (2, 3));
        hub.remove("a", &first);
        assert_eq!((before.len(), both.len()), (1, 2));
        let now = hub.listeners_of("a").expect("listeners");
        assert!(now.iter().zip([&second, &third]).all(|(kept, listener)| kept.is(listener)) && now.len() == 2);
        // A removal of a listener they do not have changes nothing : nothing is copied.
        let (Listeners::Many(held), unknown) = (now, listener(&client, "CUSTOM_APIS")) else { panic!("two listeners") };
        hub.remove("a", &unknown);
        assert!(matches!(hub.listeners_of("a"), Some(Listeners::Many(kept)) if Arc::ptr_eq(&kept, &held)));
    }

    #[test]
    fn a_listener_is_what_a_server_keeps_for_every_registration() {
        // Twenty four bytes : a server which holds a million clients keeps a million of them, and as many channels.
        assert!(std::mem::size_of::<Listener>() <= 24, "{} bytes", std::mem::size_of::<Listener>());
        assert!(std::mem::size_of::<Listeners>() <= 32, "{} bytes", std::mem::size_of::<Listeners>());
    }

    #[tokio::test]
    async fn an_event_is_looked_up_once_for_all_its_deliveries() {
        let (first_user, second_user) = (bson::oid::ObjectId::new(), bson::oid::ObjectId::new());
        let (orders, invoices) = (Bson::String("orders".to_owned()), Bson::String("invoices".to_owned()));
        let looked_up = std::sync::atomic::AtomicUsize::new(0);
        let look_up = |name: Option<&str>| {
            looked_up.fetch_add(1, Ordering::Relaxed);
            std::future::ready(name.map(str::to_owned))
        };
        let mut names = Names::default();
        assert_eq!(names.of(first_user, &orders, || look_up(Some("Orders"))).await.as_deref(), Some("Orders"));
        assert_eq!(names.of(first_user, &orders, || look_up(Some("other"))).await.as_deref(), Some("Orders"));
        // Another event, or the same id in another account, is another look up ; one which is not found is not
        // looked up again either.
        assert_eq!(names.of(first_user, &invoices, || look_up(Some("Invoices"))).await.as_deref(), Some("Invoices"));
        assert_eq!(names.of(second_user, &orders, || look_up(None)).await, None);
        assert_eq!(names.of(second_user, &orders, || look_up(Some("found later"))).await, None);
        assert_eq!(looked_up.load(Ordering::Relaxed), 3);
    }

    #[tokio::test]
    async fn the_deliveries_of_a_registration_are_logged_under_its_event_and_its_account() {
        let (app, _root) = crate::testing::app().await;
        let (client, mut frames) = client_of(Kind::ApiUser, Vec::new());
        let account = client.user().and_then(|account| account.get_object_id("_id").ok()).expect("an account");
        // A registration for an event of WebSocket Events : its deliveries are logged under that event.
        let event = bson::oid::ObjectId::new();
        let with_event = registers(&client, "CUSTOM_WS_EVENTS", Some(event));
        assert_eq!(client.delivery_of(with_event), Some((account, event)));
        // One without an event (what a tab of the panel is told), and one the client does not have : nothing is.
        let without_event = registers(&client, "BROWSER_CLIENT_SYNC_EVENTS", None);
        assert_eq!(client.delivery_of(without_event), None);
        assert_eq!(client.delivery_of(bson::oid::ObjectId::new()), None);
        // A message which is told logs what its listeners say : without a delivery to log, no database is asked.
        let listener = Listener { client: Arc::downgrade(&client), event: without_event, logged: true };
        listening(&app.ws_hub, "channel", &listener);
        let started = std::time::Instant::now();
        heard(&app, "channel", "message".to_owned()).await;
        app.background.wait_for_all().await;
        assert_eq!(sent(&mut frames), [shared("message")]);
        log_deliveries(&app, &[], "message".to_owned(), 0).await;
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
