use mdview_core::file_change::*;

#[test]
fn external_change_classification() {
    let stamp = |exists, write_time, size| FileStamp {
        exists,
        write_time,
        size,
    };
    let a = stamp(true, 100, 10);
    let b = stamp(true, 200, 10);
    let gone = FileStamp::default();
    assert_eq!(classify_change(&a, &a, false, true), ExternalChange::None);
    assert_eq!(classify_change(&a, &b, false, true), ExternalChange::Reload);
    assert_eq!(classify_change(&a, &b, true, true), ExternalChange::Ask);
    assert_eq!(classify_change(&a, &b, false, false), ExternalChange::Ask);
    assert_eq!(
        classify_change(&a, &stamp(true, 100, 11), false, true),
        ExternalChange::Reload
    );
    assert_eq!(
        classify_change(&a, &gone, false, true),
        ExternalChange::Deleted
    );
    assert_eq!(
        classify_change(&gone, &gone, false, true),
        ExternalChange::None
    );
    assert_eq!(
        classify_change(&gone, &b, true, true),
        ExternalChange::Restored
    );
}
