use ikuai_group_switch::ikuai::{
    IpObjectMutation, build_five_tuple_create_payload, build_five_tuple_update_payload,
    build_ip_object_payload, build_static_dhcp_payload, parse_dhcp_leases, parse_dhcp_statics,
    parse_envelope, parse_five_tuple_rules, parse_ip_objects, parse_online_clients,
    plan_ip_object_mutation, unique_static_tagname, validate_static_binding_delete,
};
use ikuai_group_switch::model::{
    AppConfig, DeviceFilter, is_randomized_mac, merge_devices, normalize_mac,
};
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn config_has_no_hardcoded_router_or_honk_ip() {
    let cfg = AppConfig::default();
    assert!(cfg.router_url.is_empty());
    assert!(cfg.bearer_token.is_empty());
    assert!(cfg.honk_ip.is_empty());
    assert!(!cfg.is_connection_configured());
    assert!(cfg.validate_for_connect().is_err());
    assert!(cfg.validate_for_forwarding().is_err());
}

#[test]
fn mac_normalization_and_random_detection() {
    assert_eq!(normalize_mac("B2-82-45-AE-73-C2"), "b2:82:45:ae:73:c2");
    assert!(is_randomized_mac("b2:82:45:ae:73:c2")); // 0xb2 -> locally administered
    assert!(is_randomized_mac("f6:30:9c:27:00:eb")); // 0xf6 -> locally administered
    assert!(!is_randomized_mac("70:32:17:80:9b:3e")); // 0x70 -> globally unique
    assert!(!is_randomized_mac("98:fa:9b:55:e3:fe")); // 0x98 -> globally unique
}

#[test]
fn parse_envelope_handles_ok_and_errors() {
    let ok = r#"{"code":0,"message":"Success","results":{"total":1}}"#;
    let res = parse_envelope(200, ok, "/test").unwrap();
    assert_eq!(res["total"], 1);

    assert!(parse_envelope(401, "unauthorized", "/test").is_err());
    let biz_err = r#"{"code":1001,"message":"invalid param"}"#;
    assert!(
        parse_envelope(200, biz_err, "/test")
            .unwrap_err()
            .contains("1001")
    );
}

#[test]
fn merge_devices_combines_sources_and_tracks_orphans() {
    let online = parse_online_clients(&[json!({
        "ip_addr": "10.0.0.10",
        "mac": "F6:30:9C:27:00:EB",
        "hostname": "Phone",
        "client_vendor": "Acme",
        "ssid": "5G:Home",
        "upload": 2048,
        "download": 4096,
        "static_status": 0
    })]);
    let leases = parse_dhcp_leases(&[json!({
        "ip_addr": "10.0.0.11",
        "mac": "70:32:17:80:9b:3e",
        "hostname": "Desktop",
        "interface": "lan1",
        "static_status": 1
    })]);
    let statics = parse_dhcp_statics(&[json!({
        "id": 7,
        "ip_addr": "10.0.0.11",
        "mac": "70:32:17:80:9b:3e",
        "tagname": "MyPC",
        "enabled": "yes",
        "interface": "lan1"
    })]);
    let mut aliases = BTreeMap::new();
    aliases.insert("f6:30:9c:27:00:eb".to_string(), "主力手机".to_string());

    let proxy_ips = vec!["10.0.0.10".to_string(), "10.0.0.99".to_string()];
    let (devices, orphans) = merge_devices(&online, &leases, &statics, &proxy_ips, &aliases);

    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0].display_name, "主力手机");
    assert!(devices[0].in_proxy_group);
    assert!(devices[0].online);
    assert!(devices[0].randomized_mac);

    assert_eq!(devices[1].ip, "10.0.0.11");
    assert_eq!(devices[1].display_name, "MyPC");
    assert!(devices[1].static_bound);
    assert_eq!(devices[1].static_id, Some(7));
    assert!(!devices[1].in_proxy_group);

    assert_eq!(orphans, vec!["10.0.0.99".to_string()]);
}

#[test]
fn payload_builders_use_config_values() {
    let cfg = AppConfig {
        router_url: "https://10.0.0.1".to_string(),
        bearer_token: "secret".to_string(),
        honk_ip: "10.0.0.3".to_string(),
        lan_interface: "lan2".to_string(),
        group_name: "my_proxy_grp".to_string(),
        rule_name: "my_honk_rule".to_string(),
        rule_priority: 25,
        excluded_cidrs: "10.0.0.0/8, 192.168.0.0/16".to_string(),
        ..AppConfig::default()
    };

    let static_body = build_static_dhcp_payload("lan2", "aa:bb:cc:dd:ee:ff", "10.0.0.50", "iPad");
    assert!(static_body.get("gateway").is_none());
    assert!(static_body.get("dns1").is_none());
    assert_eq!(static_body["ip_addr"], "10.0.0.50");

    let obj_body = build_ip_object_payload("my_proxy_grp", &["10.0.0.50".to_string()]);
    assert_eq!(obj_body["group_name"], "my_proxy_grp");
    assert_eq!(obj_body["group_value"][0]["ip"], "10.0.0.50");

    for ip in ["10.0.0.3", "10.0.0.0/8", "0.0.0.0", "10.0.0.5-10.0.0.9", ""] {
        assert!(build_five_tuple_create_payload(&cfg, &[ip.to_string()]).is_err());
    }
    assert!(build_five_tuple_create_payload(&cfg, &[]).is_err());
    let ips = ["10.0.0.50".to_owned(), "10.0.0.51".to_owned()];
    let rule_body = build_five_tuple_create_payload(&cfg, &ips).unwrap();
    assert_eq!(rule_body["tagname"], "my_honk_rule");
    assert_eq!(rule_body["nexthop"], "10.0.0.3");
    assert_eq!(rule_body["interface"], "lan2");
    assert_eq!(rule_body["prio"], 25);
    assert_eq!(rule_body["type"], 1);
    assert_eq!(rule_body["dst_addr_inv"], 1);
    assert_eq!(
        rule_body["src_addr"],
        json!({ "custom": ips, "object": [] })
    );
    let comment = rule_body["comment"].as_str().unwrap();
    assert!(!comment.is_empty() && comment.chars().all(|c| c.is_ascii_alphanumeric()));

    // Previous releases wrote both of these unsafe reference formats.
    let parsed_v4 = parse_five_tuple_rules(&[json!({
        "id": 9,
        "tagname": "my_honk_rule",
        "type": 1,
        "interface": "lan2",
        "nexthop": "10.0.0.2",
        "enabled": "yes",
        "prio": 10,
        "src_addr": {"custom": {}, "object": {"ipgroup": ["my_proxy_grp"]}},
        "dst_addr": {"custom": ["10.0.0.0/8"], "object": {}}
    })]);
    assert_eq!(parsed_v4[0].src_objects, vec!["my_proxy_grp"]);

    let parsed = parse_five_tuple_rules(&[json!({
        "id": 9,
        "tagname": "my_honk_rule",
        "type": 1,
        "interface": "lan2",
        "nexthop": "10.0.0.2",
        "enabled": "yes",
        "prio": 10,
        "src_addr": {"custom": [], "object": ["old_grp"]},
        "dst_addr": {"custom": [], "object": []}
    })]);
    assert_eq!(parsed[0].src_objects, vec!["old_grp"]);
    let updated = build_five_tuple_update_payload(&parsed[0], &cfg, &ips[..1]).unwrap();
    assert!(updated.get("id").is_none());
    assert_eq!(updated["enabled"], "yes");
    assert_eq!(updated["nexthop"], "10.0.0.3");
    assert_eq!(
        updated["src_addr"],
        json!({ "custom": ["10.0.0.50"], "object": [] })
    );
}

#[test]
fn parse_ip_objects_supports_string_and_object_items() {
    let objs = parse_ip_objects(&[json!({
        "id": 3,
        "group_name": "proxy_devices",
        "group_value": [{"ip": "10.0.0.10", "comment": ""}, "10.0.0.11"],
        "ref_count": 2
    })]);
    assert_eq!(objs.len(), 1);
    assert_eq!(objs[0].ips, vec!["10.0.0.10", "10.0.0.11"]);
    assert_eq!(objs[0].ref_count, 2);
}

#[test]
fn plan_ip_object_mutation_deletes_empty_unreferenced_group() {
    let unref = parse_ip_objects(&[json!({
        "id": 4,
        "group_name": "proxy_devices",
        "group_value": [{"ip": "10.0.0.104"}],
        "ref_count": 0
    })]);
    assert_eq!(
        plan_ip_object_mutation(Some(&unref[0]), &[], false).unwrap(),
        IpObjectMutation::Delete(4)
    );
    assert_eq!(
        plan_ip_object_mutation(Some(&unref[0]), &["10.0.0.105".to_string()], true).unwrap(),
        IpObjectMutation::Update(4)
    );
    assert_eq!(
        plan_ip_object_mutation(Some(&unref[0]), &["10.0.0.104".to_string()], true).unwrap(),
        IpObjectMutation::Noop
    );
    assert_eq!(
        plan_ip_object_mutation(None, &["10.0.0.104".to_string()], true).unwrap(),
        IpObjectMutation::Create
    );
    assert_eq!(
        plan_ip_object_mutation(None, &[], false).unwrap(),
        IpObjectMutation::Noop
    );

    let referenced = parse_ip_objects(&[json!({
        "id": 4,
        "group_name": "proxy_devices",
        "group_value": [{"ip": "10.0.0.104"}],
        "ref_count": 1
    })]);
    assert!(
        plan_ip_object_mutation(Some(&referenced[0]), &[], false)
            .unwrap_err()
            .contains("引用")
    );
}

#[test]
fn unique_static_tagname_avoids_collisions() {
    let existing = parse_dhcp_statics(&[
        json!({
            "id": 4,
            "ip_addr": "10.0.0.104",
            "mac": "f6:30:9c:27:00:eb",
            "tagname": "OnePlus-13T",
            "enabled": "yes",
            "interface": "lan1"
        }),
        json!({
            "id": 5,
            "ip_addr": "10.0.0.106",
            "mac": "2a:9d:a6:d7:f2:10",
            "tagname": "oneplus-13_d1cb",
            "enabled": "yes",
            "interface": "lan1"
        }),
    ]);

    assert_eq!(
        unique_static_tagname("iPad", "36:31:3b:b5:a5:c0", &existing),
        "iPad"
    );
    let collision_2 = unique_static_tagname("OnePlus-13T", "0c:bd:75:1f:d1:cb", &existing);
    assert_eq!(collision_2, "OnePlus-_d1cb_2");
    assert!(collision_2.chars().count() <= 15);
    let collision_1 = unique_static_tagname("OnePlus-13T", "aa:bb:cc:dd:ee:ff", &existing);
    assert_eq!(collision_1, "OnePlus-13_eeff");
    assert!(collision_1.chars().count() <= 15);
    let long = unique_static_tagname("VeryLongDeviceHostname2026", "aa:bb:cc:dd:ee:ff", &[]);
    assert_eq!(long, "VeryLongDeviceH");
    assert!(long.chars().count() <= 15);
}

#[test]
fn validate_static_binding_delete_enforces_safety_and_default_filter() {
    assert_eq!(DeviceFilter::default(), DeviceFilter::Online);

    let statics = parse_dhcp_statics(&[json!({
        "id": 4,
        "ip_addr": "10.0.0.104",
        "mac": "f6:30:9c:27:00:eb",
        "tagname": "OnePlus-13T",
        "enabled": "yes",
        "interface": "lan1"
    })]);
    let online = parse_online_clients(&[json!({
        "ip_addr": "10.0.0.104",
        "mac": "f6:30:9c:27:00:eb"
    })]);

    assert!(validate_static_binding_delete(&statics, &[], &[], 4, "F6-30-9C-27-00-EB").is_ok());
    assert!(validate_static_binding_delete(&statics, &[], &[], 99, "f6:30:9c:27:00:eb").is_err());
    assert!(validate_static_binding_delete(&statics, &[], &[], 4, "aa:bb:cc:dd:ee:ff").is_err());
    assert!(
        validate_static_binding_delete(
            &statics,
            &["10.0.0.104".to_string()],
            &[],
            4,
            "f6:30:9c:27:00:eb"
        )
        .is_err()
    );
    assert!(
        validate_static_binding_delete(&statics, &[], &online, 4, "f6:30:9c:27:00:eb").is_err()
    );
}
