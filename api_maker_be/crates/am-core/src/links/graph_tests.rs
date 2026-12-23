use Kind::{MySql, PostgreSql};

use super::*;

/// `shop.orders` of a server whose tables are in no schema, `shop.crm.orders` of the others : the database first.
fn at(name: &str) -> Table {
    let (database, name) = name.split_once('.').expect("a database");
    table(database, "", name)
}

fn columns(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn update(names: &[&str]) -> Event {
    Event::Update(Columns::Some(columns(names)))
}

const ANY_UPDATE: Event = Event::Update(Columns::All);

/// What a test says of a server.
struct Server {
    kind: Kind,
    facts: Facts,
}

impl Server {
    fn of(kind: Kind, tables: &[&str]) -> Self {
        let tables: BTreeSet<Table> = tables.iter().map(|name| at(name)).collect();
        let databases = tables.iter().map(|(database, _)| database.clone()).collect();
        Self { kind, facts: Facts { databases, tables, ..Facts::default() } }
    }

    fn view(mut self, name: &str, text: Option<&str>) -> Self {
        self.facts.tables.insert(at(name));
        self.facts.shows.push((at(name), Shows::Text(text.map(str::to_owned))));
        self
    }

    fn shows(mut self, name: &str, shown: &str, through: bool) -> Self {
        self.facts.shows.push((at(name), Shows::Table { table: at(shown), through }));
        self
    }

    fn trigger(mut self, of: &str, on: &[Event], text: Option<&str>) -> Self {
        let table = at(of);
        let home = (table.0.clone(), String::new());
        let runs = Runs::Text(text.map(str::to_owned));
        self.facts.triggers.push(Trigger { table, home, on: on.iter().cloned().collect(), runs, can_wait: false });
        self
    }

    /// The trigger which was added last can run at the end of the transaction.
    fn which_waits(mut self) -> Self {
        self.facts.triggers.last_mut().expect("a trigger").can_wait = true;
        self
    }

    /// The routine which was added last can write nothing itself.
    fn which_only_reads(mut self) -> Self {
        let id = self.facts.routines.last().expect("a routine").0.clone();
        self.facts.only_read.insert(id);
        self
    }

    fn reference(
        mut self,
        child: (&str, &[&str]),
        parent: (&str, &[&str]),
        on_delete: Action,
        on_update: Action,
    ) -> Self {
        self.facts.references.push(Reference {
            child: at(child.0),
            columns: columns(child.1),
            parent: at(parent.0),
            parent_columns: columns(parent.1),
            on_delete,
            on_update,
        });
        self
    }

    /// `shop.crm.count_again`, whose text is not read yet when it is none.
    fn routine(mut self, name: &str, text: Option<Option<&str>>) -> Self {
        let (database, name) = name.split_once('.').expect("a database");
        let (schema, last) = name.rsplit_once('.').unwrap_or(("", name));
        let id = RoutineId { database: database.to_owned(), id: name.to_owned() };
        self.facts.routines.push((id.clone(), schema.to_owned(), last.to_owned()));
        if let Some(text) = text {
            self.facts.texts.insert(id, text.map(str::to_owned));
        }
        self
    }

    fn graph(&self) -> Graph {
        Graph::of(self.kind, &self.facts)
    }

    /// What a write reaches, in short : the tables, `start*` for the ones which start so, `database?` for any of one.
    fn reached(&self, table: &str, event: Event) -> Vec<String> {
        said(&self.graph().follow(&at(table), &[event]))
    }

    fn of_text(&self, database: &str, text: &str) -> Vec<String> {
        said(&self.graph().follow_text(&super::super::sql::read(self.kind, text, None), database))
    }
}

fn said(reached: &Reached) -> Vec<String> {
    let mut said: Vec<String> = reached.tables.iter().map(|(database, table)| format!("{database}.{table}")).collect();
    said.extend(reached.starting.iter().map(|(database, start)| format!("{database}.{start}*")));
    said.extend(reached.databases.iter().map(|database| format!("{database}?")));
    said
}

#[test]
fn a_write_reaches_the_views_over_the_table_over_any_number_of_views() {
    let server = Server::of(MySql, &["shop.orders", "shop.customers", "shop.notes", "crm.calls"])
        .view("shop.named", Some("select `o`.`id` from (`shop`.`orders` `o` join `shop`.`customers` `c` on(1 = 1))"))
        .view("shop.short", Some("select `named`.`id` from `shop`.`named`"))
        .view("shop.all_notes", Some("select `shop`.`notes`.`id` AS `id` from `shop`.`notes`"))
        .view("crm.there", Some("select 1 from `shop`.`orders`"));
    for (table, wanted) in [
        ("shop.orders", vec!["crm.there", "shop.named", "shop.orders", "shop.short"]),
        ("shop.customers", vec!["shop.customers", "shop.named", "shop.short"]),
        ("shop.notes", vec!["shop.all_notes", "shop.notes"]),
        ("crm.calls", vec!["crm.calls"]),
        // One nobody knows.
        ("shop.new", vec!["shop.new"]),
    ] {
        for event in [Event::Insert, ANY_UPDATE, Event::Delete, Event::Truncate { cascade: false }] {
            assert_eq!(server.reached(table, event), wanted, "{table}");
        }
    }
    // A write through a view writes what it shows.
    assert_eq!(server.reached("shop.all_notes", ANY_UPDATE), ["shop.all_notes", "shop.notes"]);
    assert_eq!(server.reached("shop.short", ANY_UPDATE).len(), 5, "both tables, the views of both");
}

#[test]
fn a_view_whose_text_nobody_tells_shows_anything_of_its_database() {
    let server = Server::of(MySql, &["shop.orders", "shop.notes", "crm.calls"])
        .view("shop.secret", None)
        .view("shop.over_it", Some("select 1 from `shop`.`secret`"));
    assert_eq!(server.reached("shop.orders", Event::Insert), ["shop.orders", "shop.over_it", "shop.secret"]);
    assert_eq!(server.reached("shop.new", Event::Insert), ["shop.new", "shop.over_it", "shop.secret"]);
    assert_eq!(server.reached("crm.calls", Event::Insert), ["crm.calls"]);
}

#[test]
fn a_materialized_view_is_made_anew_without_its_tables() {
    let server = Server::of(PostgreSql, &["shop.orders", "shop.sales"]).view("shop.best", Some("SELECT * FROM sales"));
    assert_eq!(server.reached("shop.orders", Event::Insert), ["shop.orders"]);
    assert_eq!(server.of_text("shop", "REFRESH MATERIALIZED VIEW sales"), ["shop.best", "shop.sales"]);
}

#[test]
fn a_part_of_a_table_and_the_whole_one_are_written_together() {
    let server = Server::of(PostgreSql, &["shop.events", "shop.events_low", "shop.events_high", "shop.notes"])
        .shows("shop.events", "shop.events_low", true)
        .shows("shop.events", "shop.events_high", true);
    let all = ["shop.events", "shop.events_high", "shop.events_low"];
    assert_eq!(server.reached("shop.events", Event::Insert), all);
    assert_eq!(server.reached("shop.events_low", Event::Insert), ["shop.events", "shop.events_low"]);
}

#[test]
fn a_trigger_runs_with_the_events_it_is_made_for() {
    let server =
        Server::of(MySql, &["shop.orders", "shop.added", "shop.changed", "shop.gone", "shop.named", "shop.totals"])
            .trigger("shop.orders", &[Event::Insert], Some("INSERT INTO added VALUES (NEW.id)"))
            .trigger("shop.orders", &[ANY_UPDATE], Some("INSERT INTO changed VALUES (NEW.id)"))
            .trigger("shop.orders", &[Event::Delete], Some("INSERT INTO gone VALUES (OLD.id)"))
            .trigger("shop.orders", &[update(&["name"])], Some("INSERT INTO named VALUES (NEW.id)"))
            .trigger("shop.added", &[Event::Insert], Some("UPDATE totals SET x = x + 1"));
    let reached = |event: Event| server.reached("shop.orders", event);
    assert_eq!(reached(Event::Insert), ["shop.added", "shop.orders", "shop.totals"]);
    assert_eq!(reached(Event::Delete), ["shop.gone", "shop.orders"]);
    assert_eq!(reached(ANY_UPDATE), ["shop.changed", "shop.named", "shop.orders"]);
    assert_eq!(reached(update(&["name", "state"])), ["shop.changed", "shop.named", "shop.orders"]);
    assert_eq!(reached(update(&["state"])), ["shop.changed", "shop.orders"]);
    assert_eq!(server.reached("shop.added", ANY_UPDATE), ["shop.added"]);
}

#[test]
fn a_trigger_nobody_can_read_reaches_any_table_of_its_database() {
    let any = |text: Option<&str>| {
        let server =
            Server::of(PostgreSql, &["shop.orders", "shop.notes"]).trigger("shop.orders", &[Event::Insert], text);
        assert_eq!(server.reached("shop.orders", Event::Delete), ["shop.orders"]);
        server.reached("shop.orders", Event::Insert)
    };
    assert_eq!(any(None), ["shop.orders", "shop?"]);
    assert_eq!(any(Some("BEGIN EXECUTE NEW.what; END")), ["shop.orders", "shop?"]);
    assert_eq!(any(Some("BEGIN EXECUTE 'CREATE TABLE part_' || NEW.id; END")), ["shop.orders", "shop?"]);
    // The start of a name is something.
    assert_eq!(any(Some("BEGIN EXECUTE 'DELETE FROM crm.log_' || NEW.id; END")), ["shop.orders", "shop.crm.log_*"]);
    assert_eq!(any(Some("BEGIN EXECUTE 'DELETE FROM no' || NEW.id; END")), ["shop.notes", "shop.orders", "shop.no*"]);
}

#[test]
fn a_foreign_key_changes_and_removes_rows_with_the_ones_they_refer_to() {
    use Action::{Cascade, Empty, Nothing};
    let parent = || ("shop.customers", &["id"][..]);
    let server = Server::of(MySql, &["shop.customers", "shop.orders", "shop.lines", "shop.visits", "shop.calls"])
        .reference(("shop.orders", &["customer_id"]), parent(), Cascade, Cascade)
        .reference(("shop.lines", &["order_id"]), ("shop.orders", &["id"]), Cascade, Nothing)
        .reference(("shop.visits", &["customer_id"]), parent(), Empty, Nothing)
        .reference(("shop.calls", &["customer_id"]), parent(), Nothing, Empty);
    let reached = |event: Event| server.reached("shop.customers", event);
    assert_eq!(reached(Event::Insert), ["shop.customers"]);
    assert_eq!(reached(Event::Delete), ["shop.customers", "shop.lines", "shop.orders", "shop.visits"]);
    // The key of a row is changed : else nothing follows.
    assert_eq!(reached(update(&["id"])), ["shop.calls", "shop.customers", "shop.orders"]);
    assert_eq!(reached(ANY_UPDATE), ["shop.calls", "shop.customers", "shop.orders"]);
    assert_eq!(reached(update(&["name"])), ["shop.customers"]);
    assert_eq!(reached(Event::Truncate { cascade: false }), ["shop.customers"]);
    // Every table which refers to it is emptied, whatever the keys say.
    assert_eq!(reached(Event::Truncate { cascade: true }).len(), 5);
}

#[test]
fn what_a_foreign_key_changes_runs_the_triggers_of_these_rows() {
    let server = Server::of(PostgreSql, &["shop.customers", "shop.orders", "shop.moved", "shop.gone"])
        .reference(("shop.orders", &["customer_id"]), ("shop.customers", &["id"]), Action::Empty, Action::Cascade)
        .trigger("shop.orders", &[update(&["customer_id"])], Some("BEGIN INSERT INTO moved VALUES (1); END"))
        .trigger("shop.orders", &[Event::Delete], Some("BEGIN INSERT INTO gone VALUES (1); END"));
    let all = ["shop.customers", "shop.moved", "shop.orders"];
    assert_eq!(server.reached("shop.customers", Event::Delete), all);
    assert_eq!(server.reached("shop.customers", update(&["id"])), all);
}

#[test]
fn tables_which_refer_to_each_other_are_gone_through_once() {
    let server = Server::of(MySql, &["shop.teams", "shop.people"])
        .reference(("shop.teams", &["head"]), ("shop.people", &["id"]), Action::Cascade, Action::Cascade)
        .reference(("shop.people", &["team"]), ("shop.teams", &["id"]), Action::Cascade, Action::Cascade)
        .trigger("shop.teams", &[Event::Delete], Some("DELETE FROM teams WHERE id = 1"))
        .view("shop.a", Some("SELECT * FROM b"))
        .view("shop.b", Some("SELECT * FROM a, teams"));
    assert_eq!(server.reached("shop.people", Event::Delete), ["shop.a", "shop.b", "shop.people", "shop.teams"]);
}

#[test]
fn a_routine_does_what_its_text_says_and_the_ones_it_calls() {
    let server = Server::of(PostgreSql, &["shop.orders", "shop.changes", "shop.crm.notes", "shop.notes"])
        .trigger("shop.orders", &[Event::Insert], Some("BEGIN PERFORM note_change('x'); PERFORM now(); END"))
        .routine("shop.public.note_change", Some(Some("BEGIN INSERT INTO changes VALUES (1); PERFORM crm.more(); END")))
        .routine("shop.crm.more", Some(Some("BEGIN DELETE FROM crm.notes; PERFORM note_change('again'); END")))
        .routine("shop.crm.secret", Some(None))
        .routine("shop.crm.unread", None);
    assert_eq!(server.reached("shop.orders", Event::Insert), ["shop.changes", "shop.crm.notes", "shop.orders"]);
    assert_eq!(server.of_text("shop", "SELECT crm.more()"), ["shop.changes", "shop.crm.notes"]);
    assert_eq!(server.of_text("shop", "SELECT crm.secret()"), ["shop?"]);
    assert_eq!(server.of_text("shop", "SELECT public.more()"), Vec::<String>::new());
    // One whose text was not read says so, and is followed once it was.
    let graph = server.graph();
    let does = super::super::sql::read(PostgreSql, "SELECT crm.unread()", None);
    let reached = graph.follow_text(&does, "shop");
    let unread = RoutineId { database: "shop".to_owned(), id: "crm.unread".to_owned() };
    assert_eq!(reached.unread, BTreeSet::from([unread.clone()]));
    let texts = BTreeMap::from([(unread, Some("BEGIN DELETE FROM notes; END".to_owned()))]);
    assert_eq!(said(&graph.with(&texts).follow_text(&does, "shop")), ["shop.crm.notes", "shop.notes"], "any schema");
}

/// PostgreSQL refuses each write of a routine which is not `VOLATILE`. What it calls can write, and what it reads is read.
#[test]
fn a_routine_which_may_only_read_writes_nothing_itself() {
    let any = Some(Some("BEGIN RETURN QUERY EXECUTE what; END"));
    let server = Server::of(PostgreSql, &["shop.orders", "shop.notes"])
        .routine("shop.public.search", any)
        .which_only_reads()
        .routine("shop.public.search_and_note", any)
        .routine("shop.public.over_it", Some(Some("BEGIN DELETE FROM orders; PERFORM note(); END")))
        .which_only_reads()
        .routine("shop.public.note", Some(Some("INSERT INTO notes VALUES (1)")))
        .view("shop.found", Some("SELECT * FROM search('orders')"));
    assert_eq!(server.of_text("shop", "SELECT search('orders')"), Vec::<String>::new());
    assert_eq!(server.of_text("shop", "SELECT search_and_note('orders')"), ["shop?"]);
    assert_eq!(server.of_text("shop", "SELECT over_it()"), ["shop.found", "shop.notes"]);
    // Nobody knows which rows it reads : it can be any.
    let does = super::super::sql::read(PostgreSql, "SELECT search('orders')", None);
    assert!(server.graph().follow_text(&does, "shop").reads_unknown);
    assert_eq!(server.reached("shop.orders", Event::Insert), ["shop.found", "shop.orders"]);
}

/// A connection counts the rows it writes, whoever writes them : what shows them follows, and what is done only when the
/// transaction ends.
#[test]
fn what_a_connection_counted_is_followed_from_there() {
    let server = Server::of(PostgreSql, &["shop.orders", "shop.changes", "shop.notes", "shop.totals"])
        .view("shop.all_orders", Some("SELECT * FROM orders"))
        .trigger("shop.orders", &[Event::Insert], None)
        .trigger("shop.changes", &[Event::Insert], Some("BEGIN UPDATE totals SET x = x + 1; END"))
        .which_waits()
        .trigger("shop.notes", &[Event::Insert], None)
        .which_waits();
    let counted = |tables: &[&str]| said(&server.graph().counted(&tables.iter().map(|name| at(name)).collect()));
    // (Nobody knows what the trigger of the orders does : it was counted.)
    assert_eq!(counted(&["shop.orders"]), ["shop.all_orders", "shop.orders"]);
    assert_eq!(counted(&["shop.changes", "shop.orders"]).len(), 4);
    assert_eq!(counted(&["shop.changes"]), ["shop.changes", "shop.totals"]);
    assert_eq!(counted(&["shop.notes"]), ["shop.notes", "shop?"]);
    assert_eq!(counted(&["shop.new"]), ["shop.new"]);
    assert_eq!(counted(&[]), Vec::<String>::new());
}

#[test]
fn a_write_of_no_row_does_nothing_unless_something_runs_with_the_statement() {
    let server = Server::of(PostgreSql, &["shop.orders", "shop.notes", "shop.crm.orders"])
        .view("shop.all_orders", Some("SELECT * FROM public.orders"))
        .trigger("shop.notes", &[Event::Delete], Some("BEGIN DELETE FROM orders; END"))
        .routine("shop.public.note", Some(Some("INSERT INTO notes VALUES (1)")));
    let goes_by_rows =
        |text: &str| server.graph().goes_by_rows(&super::super::sql::read(PostgreSql, text, None), "Shop");
    for text in [
        "UPDATE public.orders SET a = 1",
        "WITH w AS (INSERT INTO public.orders VALUES (1) ON CONFLICT DO NOTHING RETURNING 1) SELECT count(*) FROM w",
        "SELECT set_config('role', 'anon', true); DELETE FROM public.orders",
        "SELECT 1",
    ] {
        assert!(goes_by_rows(text), "{text}");
    }
    for text in [
        "UPDATE public.notes SET a = 1",
        "SELECT note(); UPDATE public.orders SET a = 1",
        "UPDATE public.orders SET a = 1; UPDATE public.notes SET a = 1",
        "CREATE TABLE more (id INT)",
        "UPDATE public.new SET a = 1",
        "DO $$ BEGIN EXECUTE 'DELETE FROM log_' || 1; END $$",
    ] {
        assert!(!goes_by_rows(text), "{text}");
    }
}

#[test]
fn a_view_shows_what_the_functions_it_calls_read() {
    let server = Server::of(PostgreSql, &["shop.orders", "shop.customers"])
        .routine("shop.public.firsts", Some(Some("SELECT * FROM orders WHERE id < more()")))
        .routine("shop.public.more", Some(Some("SELECT max(id) FROM customers")))
        .routine("shop.public.secret", Some(None))
        .view("shop.first", Some("SELECT * FROM firsts()"))
        .view("shop.any", Some("SELECT secret()"));
    assert_eq!(server.reached("shop.orders", Event::Insert), ["shop.any", "shop.first", "shop.orders"]);
    assert_eq!(server.reached("shop.customers", Event::Insert), ["shop.any", "shop.customers", "shop.first"]);
    // It is not written with the view.
    assert_eq!(server.reached("shop.first", Event::Insert), ["shop.any", "shop.first"]);
}

#[test]
fn a_name_stands_for_the_tables_it_can_mean() {
    // A schema which is not said : any which has such a table.
    let tables = ["shop.orders", "shop.crm.orders", "shop.crm.notes", "two.orders"];
    let server = Server::of(PostgreSql, &tables);
    assert_eq!(server.of_text("shop", "DELETE FROM Orders"), ["shop.crm.orders", "shop.orders"]);
    assert_eq!(server.of_text("shop", "DELETE FROM public.orders"), ["shop.orders"]);
    assert_eq!(server.of_text("shop", "DELETE FROM crm.notes"), ["shop.crm.notes"]);
    // One nobody knows : it was made since. Not in what a trigger does : there it is a temporary one.
    assert_eq!(server.of_text("shop", "DELETE FROM made"), ["shop.made"]);
    assert_eq!(server.of_text("shop", "DELETE FROM crm.new"), ["shop.crm.new"]);
    assert_eq!(server.of_text("shop", "DELETE FROM a; DELETE FROM b; DELETE FROM a"), ["shop.a", "shop.b"]);
    let server = server.trigger("shop.orders", &[Event::Delete], Some("DELETE FROM made"));
    assert_eq!(server.reached("shop.orders", Event::Delete), ["shop.orders"]);
    // The database is what stands before the point.
    let server = Server::of(MySql, &["shop.orders", "two.orders"]);
    assert_eq!(server.of_text("shop", "DELETE FROM orders"), ["shop.orders"]);
    assert_eq!(server.of_text("shop", "DELETE FROM two.orders"), ["two.orders"]);
    assert_eq!(server.of_text("shop", "DELETE FROM three.orders"), ["three.orders"]);
}

#[test]
fn a_graph_says_what_is_to_be_read_besides() {
    let server = Server::of(MySql, &["shop.orders"])
        .routine("shop.first", Some(Some("CALL second(); CALL far.away()")))
        .routine("shop.second", None)
        .routine("shop.nobody", None)
        .trigger("shop.orders", &[Event::Insert], Some("BEGIN CALL first(); INSERT INTO log.changes VALUES (1); END"))
        .view("shop.people", Some("SELECT * FROM crm.people"));
    let graph = server.graph();
    let second = RoutineId { database: "shop".to_owned(), id: "second".to_owned() };
    assert_eq!(graph.unread, BTreeSet::from([second]), "the ones which run by themselves");
    assert_eq!(graph.outside, columns(&["crm", "far", "log"]));
}

#[test]
fn two_graphs_are_compared_by_what_they_say() {
    let server = || {
        Server::of(MySql, &["shop.orders", "shop.notes"]).view("shop.all", Some("SELECT * FROM orders")).trigger(
            "shop.orders",
            &[Event::Insert],
            Some("DELETE FROM notes"),
        )
    };
    let first = server().graph();
    assert!(first.is_as(&server().graph()));
    assert!(!first.is_as(&server().view("shop.all", Some("SELECT * FROM notes")).graph()));
    assert!(!first.is_as(&server().trigger("shop.notes", &[Event::Insert], None).graph()));
    assert!(!first.is_as(&Server::of(MySql, &["shop.orders", "shop.notes"]).graph()));
    let reference =
        |action| server().reference(("shop.notes", &["a"]), ("shop.orders", &["id"]), action, Action::Nothing);
    assert!(!reference(Action::Cascade).graph().is_as(&reference(Action::Nothing).graph()));
    // A catalog says what it knows in any order.
    let many = || {
        let server = server().trigger("shop.orders", &[Event::Insert], Some("DELETE FROM customers"));
        let one = server.reference(("shop.notes", &["a"]), ("shop.orders", &["id"]), Action::Cascade, Action::Nothing);
        one.reference(("shop.visits", &["b"]), ("shop.orders", &["id"]), Action::Empty, Action::Nothing)
    };
    let mut other_way = many();
    other_way.facts.triggers.reverse();
    other_way.facts.references.reverse();
    assert!(many().graph().is_as(&other_way.graph()));
    // One table more, which nothing hangs together with : nobody who wrote until then reached less than he was told.
    let mut one_more = server();
    one_more.facts.tables.insert(at("shop.new"));
    assert!(!first.is_as(&one_more.graph()));
    assert!(first.links_as(&one_more.graph()) && one_more.graph().links_as(&first));
    assert!(!first.links_as(&many().graph()));
    // A routine more : who called it until then was told that it does nothing.
    let with = |text: Option<Option<&str>>| server().routine("shop.count_again", text).graph();
    let unread = || with(None);
    assert!(!first.is_as(&unread()) && !first.links_as(&unread()) && !unread().links_as(&first));
    assert!(unread().is_as(&unread()));
    let reads = |table: &str| with(Some(Some(&format!("SELECT * FROM {table}"))));
    assert!(reads("notes").is_as(&reads("notes")));
    for other in [reads("orders"), with(Some(None)), with(Some(Some("DELETE FROM notes")))] {
        assert!(!reads("notes").is_as(&other) && !reads("notes").links_as(&other));
    }
    // Somebody asked what it does meanwhile, which he was told then. The other way round nobody can say that it is the same.
    assert!(unread().is_as(&reads("notes")) && unread().links_as(&reads("notes")));
    assert!(!reads("notes").is_as(&unread()));
    let other_name = server().routine("shop.count_twice", None).graph();
    assert!(!unread().is_as(&other_name));
}

#[test]
fn a_trigger_which_gives_the_key_of_its_row_a_value_changes_the_rows_which_refer_to_it() {
    let shop = |kind: Kind, trigger: Option<&str>| {
        let server = Server::of(kind, &["shop.articles", "shop.comments"]).reference(
            ("shop.comments", &["article"]),
            ("shop.articles", &["slug"]),
            Action::Cascade,
            Action::Cascade,
        );
        match trigger {
            Some(text) => server.trigger("shop.articles", &[ANY_UPDATE], Some(text)),
            None => server,
        }
    };
    let (both, one) = (vec!["shop.articles", "shop.comments"], vec!["shop.articles"]);
    for (kind, text) in [
        (PostgreSql, "BEGIN NEW.slug := lower(NEW.title); RETURN NEW; END"),
        (PostgreSql, "BEGIN NEW.slug = lower(NEW.title); RETURN NEW; END"),
        (PostgreSql, "BEGIN SELECT lower(NEW.title) INTO NEW.slug; RETURN NEW; END"),
        (PostgreSql, "BEGIN NEW := prepared(NEW); RETURN NEW; END"),
        (MySql, "SET NEW.slug = LOWER(NEW.title)"),
    ] {
        assert_eq!(shop(kind, Some(text)).reached("shop.articles", update(&["title"])), both, "{kind:?} : {text}");
    }
    assert_eq!(shop(MySql, None).reached("shop.articles", update(&["title"])), one);
    assert_eq!(shop(MySql, None).reached("shop.articles", update(&["slug"])), both);
    let stamp = "SET NEW.changed = NOW()";
    assert_eq!(shop(MySql, Some(stamp)).reached("shop.articles", update(&["title"])), one);
    // The function a trigger runs, and one nobody can read.
    for (text, wanted) in [
        (Some("BEGIN NEW.slug := lower(NEW.title); RETURN NEW; END"), both.clone()),
        (Some("BEGIN NEW.changed := now(); RETURN NEW; END"), one.clone()),
        (None, vec!["shop.articles", "shop.comments", "shop?"]),
    ] {
        let mut server = shop(PostgreSql, None).routine("shop.public.prepare", Some(text));
        let runs = Runs::Routine(RoutineId { database: "shop".to_owned(), id: "public.prepare".to_owned() });
        let (table, home) = (at("shop.articles"), ("shop".to_owned(), String::new()));
        server.facts.triggers.push(Trigger { table, home, on: BTreeSet::from([ANY_UPDATE]), runs, can_wait: false });
        assert_eq!(server.reached("shop.articles", update(&["title"])), wanted, "{text:?}");
    }
}

#[test]
fn a_text_can_go_to_another_database() {
    let server = Server::of(MySql, &["shop.orders", "two.orders"]);
    assert_eq!(
        server.of_text("shop", "USE two; DELETE FROM orders; DELETE FROM shop.orders"),
        ["shop.orders", "two.orders"]
    );
}

#[test]
fn a_text_says_what_it_reads() {
    let server = Server::of(PostgreSql, &["shop.orders", "shop.crm.orders", "shop.notes"])
        .routine("shop.public.count_again", Some(Some("SELECT count(*) FROM notes")))
        .routine("shop.public.anything", Some(None))
        .routine("shop.public.later", None);
    let read = |text: &str| {
        let reached = server.graph().follow_text(&super::super::sql::read(PostgreSql, text, None), "Shop");
        let mut read: Vec<String> =
            reached.reads.iter().map(|(database, table)| format!("{database}.{table}")).collect();
        read.extend(reached.reads_unknown.then(|| "?".to_owned()));
        read
    };
    assert_eq!(read("SELECT * FROM crm.orders JOIN made ON true"), ["shop.crm.orders", "shop.made"]);
    assert_eq!(read("SELECT now()"), Vec::<String>::new());
    assert_eq!(read("SELECT count_again()"), ["shop.notes"]);
    assert_eq!(read("SELECT * FROM notes, anything()"), ["shop.notes", "?"]);
    assert_eq!(read("SELECT later()"), ["?"], "until it was read");
}

#[test]
fn a_table_which_is_made_or_removed_is_another_one_with_what_shows_it() {
    let server = Server::of(PostgreSql, &["shop.orders", "shop.crm.orders", "shop.sums", "shop.notes"])
        .view("shop.sums", Some("SELECT count(*) FROM public.orders"))
        .routine(
            "shop.public.again",
            Some(Some("BEGIN DROP TABLE IF EXISTS fresh; CREATE TABLE fresh AS SELECT * FROM notes; END")),
        )
        .routine("shop.public.once", Some(Some("BEGIN CREATE TABLE IF NOT EXISTS notes (a int); END")));
    let graph = server.graph();
    let of = |text: &str| {
        let reached = graph.follow_text(&super::super::sql::read(PostgreSql, text, None), "shop");
        let names =
            |tables: &BTreeSet<Table>| tables.iter().map(|(_, table)| table.clone()).collect::<Vec<_>>().join(" ");
        (names(&reached.changed), names(&reached.tables), reached.defines || !reached.databases.is_empty())
    };
    let said = |changed: &str, tables: &str, anything: bool| (changed.to_owned(), tables.to_owned(), anything);
    assert_eq!(of("ALTER TABLE public.orders DROP COLUMN a"), said("orders", "orders sums", false));
    // (Whoever runs it says in which schemas a name is looked for.)
    assert_eq!(of("DROP TABLE orders"), said("crm.orders orders", "crm.orders orders sums", false));
    assert_eq!(of("CREATE VIEW recent AS SELECT * FROM notes"), said("recent", "recent", false));
    assert_eq!(of("CREATE TABLE IF NOT EXISTS notes (a int)"), said("", "", false), "it is there");
    assert_eq!(of("CREATE TABLE IF NOT EXISTS other (a int)"), said("other", "other", false));
    assert_eq!(of("SELECT again()"), said("fresh", "fresh", false), "a table no catalog told of yet");
    assert_eq!(of("SELECT once()"), said("", "", false));
    assert!(of("CREATE TRIGGER t AFTER INSERT ON notes EXECUTE FUNCTION f()").2, "it can reach any table from now on");
    // What shows a table in the graph which is read next is told of once more.
    let again = graph.shown_with(&BTreeSet::from([at("shop.orders"), at("shop.recent")]));
    assert_eq!(again.tables, BTreeSet::from([at("shop.orders"), at("shop.recent"), at("shop.sums")]));
}

#[test]
fn a_trigger_can_run_for_a_statement_which_changes_no_row() {
    let server = Server::of(PostgreSql, &["shop.orders", "shop.notes", "shop.log"])
        .shows("shop.recent", "shop.orders", true)
        .shows("shop.sums", "shop.orders", false)
        .trigger("shop.orders", &[ANY_UPDATE], Some("INSERT INTO log VALUES (1)"));
    let graph = server.graph();
    let there: Vec<&str> = ["shop.orders", "shop.recent", "shop.sums", "shop.notes", "shop.unknown"]
        .into_iter()
        .filter(|table| graph.has_triggers(&at(table)))
        .collect();
    assert_eq!(there, ["shop.orders", "shop.recent"], "a write of a view which shows one table is a write of that one");
}
