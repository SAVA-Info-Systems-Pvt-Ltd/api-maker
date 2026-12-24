use super::*;

/// The classes of an account, each by its path and its code.
fn library<'c>(family: Family, classes: &[(&'c str, &'c str)]) -> Library<'c> {
    let class = |(path, code): &(&'c str, &'c str)| ClassCode {
        name: path.rsplit('/').next().unwrap_or(path),
        path: (*path).to_owned(),
        family,
        code,
    };
    Library::of(classes.iter().map(class).collect())
}

/// What each call of a code runs in the classes of an account, as a report names it : `?` in front of a method the class
/// does not show.
fn runs(library: &Library<'_>, family: Family, code: &str) -> Vec<String> {
    let source = Source::read(code, family);
    let names = library.names_of(&source, None);
    let run = source.calls().into_iter().filter_map(|call| library.runs(&call, &names, None));
    run.map(|runs| match runs {
        Runs::Method(class, method) => format!("{} of {}", library.label(class, method), library.classes[class].path),
        Runs::Unknown(class, method) => format!("? {method} of {}", library.classes[class].path),
    })
    .collect()
}

const WALLETS: &str = "export default class Wallets {
    constructor(private g: any) {}
    static give(g: any, id: string) { return id; }
    take(id: string) { return id; }
}
export class Receipts { static of(g: any) { return 1; } }
export const LIMITS = { most: 5 };
export function top(g: any) { return 2; }";

#[test]
fn a_name_stands_for_what_its_import_takes() {
    let library = library(Family::JavaScript, &[("cloud/Wallets", WALLETS)]);
    let runs = |code: &str| runs(&library, Family::JavaScript, code);
    for import in [
        "import Wallets from 'cloud/Wallets';",
        "import Wallets from './cloud/Wallets';",
        "import Wallets from '../utility_classes/cloud---Wallets/Wallets';",
        "import { Wallets } from 'cloud/Wallets';",
        "import { Receipts, Wallets as Wallets } from 'cloud/Wallets.ts';",
        "const Wallets = require('cloud/Wallets');",
        "const { Wallets } = require('cloud/Wallets');",
    ] {
        assert_eq!(
            runs(&format!("{import}\nconst main = async (g) => Wallets.give(g, 1);")),
            ["Wallets.give of cloud/Wallets"],
            "{import}"
        );
    }
    assert_eq!(
        runs(
            "import * as w from 'cloud/Wallets';\nconst main = async (g) => { w.top(g); w.Receipts; return top(g); };"
        ),
        ["Wallets.top of cloud/Wallets"],
        "a function nobody imported is another one"
    );
    assert_eq!(
        runs(
            "import W, { top as best, Receipts } from 'cloud/Wallets';\nconst main = async (g) => { best(g); Receipts.of(g); const w = new W(g); w.take(1); w.lost(2); };"
        ),
        [
            "Wallets.top of cloud/Wallets",
            "Receipts.of of cloud/Wallets",
            "Wallets.take of cloud/Wallets",
            "? lost of cloud/Wallets"
        ]
    );
    // Of another module, or of no module.
    assert_eq!(
        runs("import { Wallets } from 'some-package';\nconst main = async (g) => Wallets.give(g, 1);"),
        Vec::<String>::new()
    );
    assert_eq!(runs("const main = async (g) => wallets.give(g, 1);"), Vec::<String>::new());
}

#[test]
fn two_classes_of_one_name_are_told_apart_by_their_folders() {
    let library = library(
        Family::JavaScript,
        &[
            ("cloud/Wallets", WALLETS),
            ("shop/Wallets", "export default class Wallets { static give(g) { return 0; } }"),
        ],
    );
    let runs = |module: &str| {
        runs(
            &library,
            Family::JavaScript,
            &format!("import Wallets from '{module}';\nconst main = async (g) => Wallets.give(g, 1);"),
        )
    };
    assert_eq!(runs("shop/Wallets"), ["Wallets.give of shop/Wallets"]);
    assert_eq!(runs("cloud/Wallets"), ["Wallets.give of cloud/Wallets"]);
    assert_eq!(runs("Wallets"), Vec::<String>::new(), "nobody knows which one");
}

#[test]
fn a_class_the_code_declares_itself_is_not_the_one_of_the_account() {
    let library = library(Family::JavaScript, &[("cloud/Wallets", WALLETS)]);
    let own = "class Wallets { static give(g) { return 1; } }\nconst main = async (g) => Wallets.give(g);";
    assert_eq!(runs(&library, Family::JavaScript, own), Vec::<String>::new());
    // Nor is one no import takes.
    assert_eq!(runs(&library, Family::JavaScript, "const main = async (g) => Wallets.give(g);"), Vec::<String>::new());
}

#[test]
fn a_method_is_looked_for_in_the_types_a_type_is_made_from() {
    let library = library(
        Family::JavaScript,
        &[
            ("Base", "export default class Base { find(g) { return 1; } save(g) { return 2; } }"),
            (
                "cloud/Store",
                "import Base from 'Base';\nexport class Middle extends Base { save(g) { return 3; } }\nexport default class Store extends Middle { own(g) { return 4; } }",
            ),
            (
                "Ring",
                "export default class Ring extends Ring2 { a(g) { return 1; } }\nexport class Ring2 extends Ring { b(g) { return 1; } }",
            ),
        ],
    );
    let runs = |code: &str| runs(&library, Family::JavaScript, code);
    assert_eq!(
        runs(
            "import Store from 'cloud/Store';\nconst main = async (g) => { const s = new Store(); s.own(g); s.save(g); s.find(g); s.none(g); };"
        ),
        ["Store.own of cloud/Store", "Middle.save of cloud/Store", "Base.find of Base", "? none of cloud/Store"]
    );
    // Types which are made from each other end the search.
    assert_eq!(
        runs("import Ring from 'Ring';\nconst main = async (g) => { const r = new Ring(); r.b(g); r.none(g); };"),
        ["Ring2.b of Ring", "? none of Ring"]
    );
}

#[test]
fn the_classes_a_code_leads_to() {
    let library = library(
        Family::JavaScript,
        &[
            (
                "cloud/Orders",
                "import Wallets from 'cloud/Wallets';\nexport default class Orders { static pay(g) { return Wallets.give(g, 1); } }",
            ),
            ("cloud/Wallets", WALLETS),
            ("Unused", "export default class Unused { static x() {} }"),
            ("Later", "export default class Later { static x() { return `${Unused.x()}`; } }"),
        ],
    );
    let paths = |code: &str| -> Vec<&str> {
        let source = Source::read(code, Family::JavaScript);
        let mut paths: Vec<&str> = library
            .all_spoken_of(library.spoken_of(&source))
            .into_iter()
            .map(|at| library.classes[at].path.as_str())
            .collect();
        paths.sort_unstable();
        paths
    };
    assert_eq!(
        paths("import Orders from 'cloud/Orders';\nconst main = (g) => Orders.pay(g);"),
        ["cloud/Orders", "cloud/Wallets"]
    );
    assert_eq!(paths("const lazy = await import('cloud/Orders');"), ["cloud/Orders", "cloud/Wallets"], "by its path");
    assert_eq!(paths("const main = (g) => Later.x();"), ["Later", "Unused"], "also from inside a text");
    assert_eq!(paths("const main = (g) => 1;"), Vec::<&str>::new());
}

#[test]
fn a_text_which_never_changes_is_read_from_its_class() {
    let library = library(
        Family::JavaScript,
        &[(
            "cloud/Tables",
            "export const ORDERS = 'orders';\nexport default class Tables { static readonly WALLETS = 'wallets'; static other = pick(); }",
        )],
    );
    let source = Source::read("import Tables, { ORDERS as TABLE } from 'cloud/Tables';", Family::JavaScript);
    let names = library.names_of(&source, None);
    assert_eq!(library.constant(&names, Some("Tables"), "WALLETS"), Some("wallets"));
    assert_eq!(library.constant(&names, None, "TABLE"), Some("orders"));
    assert_eq!(library.constant(&names, Some("Tables"), "other"), None);
    assert_eq!(library.constant(&names, Some("Nobody"), "WALLETS"), None);
}
