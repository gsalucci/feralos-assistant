//! The extension of a configuration file in a path is the kind of a file, not a word of the request:
//! `/etc/nginx/nginx.conf` has no `conf` for the snapshots module (the btrbk configuration file).

use assistant::router::{self, Text};

fn best(request: &str) -> String {
    let tools = assistant::catalog::builtin_tools();
    let descs = router::descriptions(router::STEP1, &tools);
    router::rank(&tools, &descs, request, Text::Full)[0].0.clone()
}

#[test]
fn the_pieces_of_a_path_do_not_route_the_request() {
    for request in [
        "restart nginx with config /etc/nginx/nginx.conf",
        "restart nginx with the config file /etc/nginx/nginx.conf",
        "restart nginx with config /etc/nginx/nginx.cfg",
    ] {
        assert_eq!(best(request), "services", "{request}");
    }
}

#[test]
fn a_block_device_path_still_names_the_disks() {
    assert_eq!(best("format /dev/sdb1 as ext4"), "disks");
}
