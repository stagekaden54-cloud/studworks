use studworks_engine_core::Transform;

#[test]
fn default_transform_is_identity() {
    let transform = Transform::default();

    assert_eq!(transform.position, [0.0; 3]);
    assert_eq!(transform.rotation_degrees, [0.0; 3]);
    assert_eq!(transform.scale, [1.0; 3]);
    assert!(transform.is_finite());
}

#[test]
fn transform_detects_non_finite_values() {
    let transform = Transform::new([f32::NAN, 0.0, 0.0], [0.0; 3], [1.0; 3]);

    assert!(!transform.is_finite());
}
