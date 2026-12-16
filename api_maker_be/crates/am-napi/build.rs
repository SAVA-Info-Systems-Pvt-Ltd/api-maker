//! An addon of Node.js is linked against the program which loads it (on Windows it looks the functions of Node-API up
//! in that program when it is loaded : see Cargo.toml).

fn main() {
    napi_build::setup();
}
