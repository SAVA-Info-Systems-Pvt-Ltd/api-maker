# Vendored crates

Each crate here is a copy of a published crate with changes of our own, used through `[patch.crates-io]` of the
workspace `Cargo.toml`. A copy gets no fix of its authors by itself, so what was changed is kept apart from the
copy, and both are checked :

- `patches/<crate>.patch` is the exact difference between the crate as it was published and its copy (the files
  which were left out are named at its head). It applies to the published sources as it is
  (`patch -p1 -d <crate>-<version> < vendor/patches/<crate>.patch`), which is how a copy moves to a newer version.
- `scripts/dev/vendored-drivers.sh` downloads the published crates and holds the copies against them : it fails when
  a patch file is not the difference there is (exit 1 : the copy was changed without it), and when a crate has a
  newer version than its copy (exit 2). `scripts/dev/vendored-drivers.sh write` writes the patch files anew after a
  copy was changed on purpose. Run it on a schedule, once a week, and after every change of this folder.

The changes which are of use to everybody (the status of a result and the capabilities of a connection in
`mysql_async`, a cluster time which did not move in `mongodb`) are worth proposing to the authors of the crates : a
copy which is no longer needed is the best outcome.

## mongodb 3.9.1

A copy of the crate as published, with one change of how an answer's cluster time reaches the topology. Every answer
of a replica set or a sharded cluster carries the cluster time (`$clusterTime`). Upstream hands each one to the worker
of the topology (`src/client/executor.rs`, `update_cluster_time`) and waits until that worker acknowledged it ; the
worker then publishes a copy of the whole topology (`src/sdam/topology.rs`, `TopologyWorker::advance_cluster_time`),
whether the time moved or not. Here an operation hands it on only when it is newer than the time the topology has
(the state it last published says which), and the worker publishes nothing for a time which is not newer.

Why : the worker is one task for the whole client. Reads do not move the cluster time, so nearly every operation of
a server which answers reads waited for that one task, and every one of them made it copy the topology : measured
on a `GET` of the generated APIs of a collection of ten documents (a replica set of one member on the same machine),
6 % of the work of a request was the worker, and the operations of all the threads queued behind it. Nothing else
changes : a newer time goes to the topology as before, and the session of an operation advances its own time as
before.

A second change, of what an operation costs beside its round trip. Upstream spawns a task for every implicit session
(each operation has one, `src/client/session.rs`) and for every cursor (`src/cursor/raw_batch.rs`), only for what
their drop may have to do later (`Client::register_async_drop`) : a session checks its server session back into the
pool on that task, behind the lock of tokio of the pool (`src/client/session/pool.rs`), and a cursor kills itself on
the server. Here the pool is behind a lock of the standard library (it is never held across an await), a dropped
session checks in where it is dropped, and the task is made only where a drop can need it : for an explicit session
(a transaction which is still in progress is aborted on it) and for a cursor the server did not end with its first
batch (`killCursors`). A `find` whose rows came in one batch, as nearly every one of an API does, spawned two tasks
and woke them again when it was over ; it spawns none.

A third change, of how an operation in progress learns that its pool was cleared (the monitor of the server timed
out : `src/cmap/worker.rs`, `clear`). Upstream hands every connection checked out a receiver of a broadcast channel,
which the operation listens to while it waits for its answer (`src/cmap/conn.rs`, `send_message_with_cancellation`) :
the receiver took the one lock of the channel when it was made, each time it was polled, and when it went, so the
operations of every thread of the process queued on that lock. Here the channel is a watch channel : a receiver made
when the connection is checked out sees a change of the value made after that (the same notice), with a version read
without a lock, and the waiters are spread over the locks of eight lists. A sender which is gone still cancels nothing.

A fourth change, of what an operation copies. Upstream's watch channel of the topology holds the state itself, and every
operation clones it to select a server (`src/sdam/topology.rs`, `observe_latest`) : the description of every server of
the topology, with the `hello` it answered, and a map of the servers. Here the channel holds an `Arc` of the state,
published once when it changes. In `src/cmap/conn.rs`, `Connection::take` leaves a stream with the smallest buffers
behind : it is dropped at once, and `BufStream::new` made and zeroed two buffers of 8 KiB for it each time a connection
went back to its pool.

Used through `[patch.crates-io]` of the workspace `Cargo.toml`. To move to a newer version : copy the new version
here and make the same changes.

## mysql_async 0.37.1

A copy of the crate as published, with two changes. In `src/opts/mod.rs` (`Opts::get_capabilities`) : the client
does not ask the server for `CLIENT_MULTI_STATEMENTS` and `CLIENT_LOCAL_FILES`. In
`src/queryable/query_result/mod.rs` : `QueryResult::status` gives the status of the server as its last answer
reported it, which upstream keeps to itself, and `QueryResult::next_raw` hands over the bytes of the packet of the
next row without making a `Row` of them (each value of a `Row` is a vector of its own). In `src/io/read_packet.rs`
and `src/conn/mod.rs` : the time of the last exchange with the server (`last_io`, which only tells whether a
connection stayed unused longer than `wait_timeout` or `conn_ttl`) is taken when a packet is sent, not for every
packet which arrives : a read of 10 rows of 15 columns read the clock 26 times. In `src/queryable/stmt.rs`
(`read_column_defs_shared`, used by `src/conn/routines/helpers.rs`) : a connection keeps the packets of the column
definitions of its last result set with the columns read from them, and a result set whose packets are the same
bytes gets those columns again instead of reading 15 definitions (each a handful of vectors) anew. In
`src/conn/mod.rs` as well : a connection carries a note of whoever uses its pool (`Conn::note`, `Conn::set_note`),
which nothing in the crate reads, and can be taken out of the database it is in (`Conn::leave_database`) without
leaving its pool.

Why : upstream asks for both on every connection and has no option to turn them off. With
`CLIENT_MULTI_STATEMENTS`, the text `SELECT ...; DROP TABLE ...` runs both statements. The MySQL driver of the
Node.js backend (mysql2) does not ask for it unless `multipleStatements: true` is set, which API Maker never does,
so there the server answers such a text with a syntax error. The `find` of a request can carry SQL text of its own
(`__:`), and API Maker has APIs which run a query an account wrote : both must stay one statement.

The rows of an answer are written as JSON straight from the bytes of their packets : a `Row` costs an allocation
per value for nothing then.

A connection stays in the database a statement went to (`USE two`) : neither the pool nor a reset
(`COM_RESET_CONNECTION`) takes it back. The note says where it was left, so that the next one who gets it from the
pool is not there without knowing (`crates/am-core/src/engine/places.rs`). Kept beside the pool, by the number of
the connection, it would be the note of another one : a server which starts again counts from the beginning.

The status is part of what the driver of the Node.js backend (mysql2) says about a statement which gives no rows
(`serverStatus` of its `ResultSetHeader`), and that is what the generated APIs and the plain statements of an
account are answered with.

Used through `[patch.crates-io]` of the workspace `Cargo.toml`. To move to a newer version : copy the new version
here and make the same changes.
