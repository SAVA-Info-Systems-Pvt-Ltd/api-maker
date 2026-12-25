//! Packs the files of the runners (`assets`) for the program : see the crate am-packed.

fn main() {
    am_packed::build::pack(&["assets"]);
}
