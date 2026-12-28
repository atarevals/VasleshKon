use vk_core::links::Link;

#[test]
fn every_link_is_the_page_the_original_opens() {
    let repository = "https://github.com/atarevals/VasleshKon";
    let pages = [
        "",
        "/issues/new/choose",
        "/issues/new?template=connection-issue.yml",
        "/releases/latest",
    ];
    for (link, page) in Link::ALL.into_iter().zip(pages) {
        assert_eq!(link.address(), format!("{repository}{page}"), "{link:?}");
    }
}
