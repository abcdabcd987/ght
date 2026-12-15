use super::*;
use serde_json::json;

#[test]
fn only_actual_description_images_are_discovered() {
    let md = "![one][img]\n\n[img]: a.svg\n\n<p><img src='b.png' alt='two'></p>\n\n`![code](x)`\n\n~~~\n<img src='not.jpg'>\n~~~\n\n<!-- <img src='not.jpg'> -->\n\n![again](a.svg)";
    assert_eq!(references(md), ["a.svg", "b.png"]);
    let badges = "![badge](https://example.org/badge.svg)\n".repeat(20);
    assert_eq!(references(&(badges + "![plot](data.svg)")), ["data.svg"]);
}

#[test]
fn plotting_doctype_is_accepted_without_entity_expansion() {
    let plot = br#"<?xml version="1.0" encoding="utf-8" standalone="no"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN"
  "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
<svg xmlns="http://www.w3.org/2000/svg" width="30" height="24"><rect width="4" height="6"/></svg>"#;
    assert_eq!(mime(plot), Some("image/svg+xml"));
    assert_eq!(
        mime(br#"<!DOCTYPE svg [<!ENTITY a "test">]><svg>&a;</svg>"#),
        None
    );
}

#[test]
fn private_image_resolution_binds_body_revision_and_asset_uuid() {
    let mut pr = crate::demo::pull_request().summary;
    let id = "e41b8450-b627-4ba7-a6bc-f1e18762600f";
    pr.body = format!("![image](https://github.com/user-attachments/assets/{id})");
    let image = format!("https://private-user-images.githubusercontent.com/10/295-{id}.svg");
    let data = json!({"data":{"repository":{"pullRequest":{"number":pr.number,"headRefOid":pr.head_sha,
        "body":pr.body,"bodyHTML":format!(r#"<img src="https://example.org/{id}.svg"><img src="{image}">"#)}}}});
    let sources = rendered_uploads(&pr, &data);
    assert!(!matches_upload(&sources[0], id));
    assert!(matches_upload(&sources[1], id));
    assert!(!matches_upload(
        &sources[1],
        "e41b8450-b627-4ba7-a6bc-f1e18762601f"
    ));
    assert_eq!(upload_id(&references(&pr.body)[0]), Some(id));
    assert!(https("http://private-user-images.githubusercontent.com/foo").is_none());
    assert!(https("https://github.com@invalid.example:8080/").is_none());
    pr.head_sha.push('x');
    assert!(rendered_uploads(&pr, &data).is_empty());
    pr.head_sha.pop();
    pr.body.push('x');
    assert!(rendered_uploads(&pr, &data).is_empty());
}

#[test]
fn snapshot_includes_svg_bytes_not_the_cdn_location() {
    let id = "https://github.com/user-attachments/assets/e41b8450-b627-4ba7-a6bc-f1e18762600f";
    let images = Images(BTreeMap::from([(id.to_owned(), DEMO_SVG.to_vec())]));
    let body = format!("<img src=\"{id}\">");
    assert_eq!(mime(DEMO_SVG), Some("image/svg+xml"));
    assert_eq!(mime(b"<html><svg/></html>"), None);
    assert_eq!(mime(b"not an image"), None);
    assert!(images.embedded(&body, 64).is_empty());
    assert!(images.embedded("", MAX_BYTES).is_empty());
    let embedded = images.embedded(&body, MAX_BYTES);
    assert!(embedded[id].starts_with("data:image/svg+xml;base64,"));
    assert_eq!(
        STANDARD
            .decode(embedded[id].split_once(',').unwrap().1)
            .unwrap(),
        DEMO_SVG
    );
}
