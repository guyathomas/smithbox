//! Making and changing objects by field name.

use sb_havok::{file, profile, HavokDocument, HavokFileInfo, HavokSource, ObjectGraph, ObjectId, Record, Value};
use sb_io::{Quaternion, Vector4};

/// A document made from nothing.
fn document(profile: &'static sb_havok::HavokProfile, source: HavokSource) -> HavokDocument {
    let mut objects = ObjectGraph::new(profile.registry());
    let skeleton = objects.create("hkaSkeleton").unwrap();
    let mut bone = objects.new_record("hkaBone").unwrap();
    bone.set("name", "Pelvis").unwrap();
    bone.set("m_lockTranslation", true).unwrap();
    let mut pose = objects.new_record("hkQsTransform").unwrap();
    pose.set("rotation", Quaternion::new(0.0, 0.0, 0.0, 1.0)).unwrap();
    pose.set("scale", Vector4::new(1.0, 1.0, 1.0, 1.0)).unwrap();
    objects[skeleton].set("name", "Master").unwrap();
    objects[skeleton].set("bones", vec![bone]).unwrap();
    objects[skeleton].set("referencePose", vec![pose]).unwrap();
    objects[skeleton].set("parentIndices", vec![-1i16]).unwrap();

    let mut variant = objects.new_record("hkRootLevelContainer::NamedVariant").unwrap();
    variant.set("className", "hkaSkeleton").unwrap();
    variant.set("variant", skeleton).unwrap();
    let root = objects.create("hkRootLevelContainer").unwrap();
    objects[root].set("namedVariants", vec![variant]).unwrap();
    HavokDocument { profile, info: HavokFileInfo::default(), objects, root, compendium: None, source }
}

#[test]
fn new_documents_can_be_written_and_read() {
    let files = [
        (&profile::DS3, HavokSource::Packfile(None)),
        (&profile::SDT, HavokSource::Tagfile(None)),
        (&profile::ER, HavokSource::Tagfile(None)),
        (&profile::AC6, HavokSource::Tagfile(None)),
    ];
    for (profile, source) in files {
        let data = document(profile, source).write().unwrap();
        let read = HavokDocument::read(&data, profile, None).unwrap();
        let variants = read.root().list::<Record>("namedVariants").unwrap();
        assert_eq!(variants[0].str("name").unwrap(), None);
        assert_eq!(variants[0].str("className").unwrap(), Some("hkaSkeleton"));
        let skeleton = &read.objects[variants[0].pointer("variant").unwrap().unwrap()];
        assert_eq!(skeleton.str("name").unwrap(), Some("Master"));
        assert_eq!(skeleton.list::<i16>("parentIndices").unwrap(), [-1]);
        let bones = skeleton.list::<Record>("bones").unwrap();
        assert!(bones[0].bool("lockTranslation").unwrap());
        let pose = &skeleton.list::<Record>("referencePose").unwrap()[0];
        assert_eq!(pose.quaternion("rotation").unwrap(), Quaternion::new(0.0, 0.0, 0.0, 1.0));
        assert_eq!(pose.vector4("scale").unwrap(), Vector4::new(1.0, 1.0, 1.0, 1.0));
        assert_eq!(read.objects.objects_of("hkReferencedObject").count(), 1);
        assert_eq!(read.write().unwrap(), data);
    }
}

#[test]
fn fields_only_take_values_of_their_type() {
    let objects = ObjectGraph::new(profile::DS3.registry());
    let mut skeleton = objects.new_record("hkaSkeleton").unwrap();
    let before = skeleton.clone();
    assert!(skeleton.set("nothing", 1).is_err());
    assert!(skeleton.set("name", 1).is_err());
    assert!(skeleton.set("bones", vec![1i32]).is_err());
    assert!(skeleton.set("bones", vec![before.clone()]).is_err());
    assert_eq!(skeleton, before);
    assert!(skeleton.int::<i32>("name").is_err());
    assert!(skeleton.list::<u32>("parentIndices").is_err());
    assert!(objects.new_record("hkaNothing").is_err());

    // Integers and enums take any type, but not any value
    let mut binding = objects.new_record("hkaAnimationBinding").unwrap();
    binding.set("blendHint", 1u64).unwrap();
    assert_eq!(binding.int::<u8>("blendHint").unwrap(), 1);
    assert!(binding.set("blendHint", 1000).is_err());
    assert_eq!(binding.get("blendHint"), Some(&Value::Int(1)));
}

#[test]
fn broken_graphs_are_not_written() {
    let mut document = document(&profile::DS3, HavokSource::Packfile(None));
    let root = document.root;
    let variants = document.objects[root].list_mut::<Record>("namedVariants").unwrap();
    variants[0].set("variant", ObjectId(100)).unwrap();
    assert!(document.write().is_err());
    document.root = ObjectId(100);
    assert!(document.write().is_err());
}

/// The game would take the object for one of the pointer's class.
#[test]
fn pointers_only_lead_to_objects_of_their_class() {
    let files = [
        (&profile::DS3, HavokSource::Packfile(None)),
        (&profile::SDT, HavokSource::Tagfile(None)),
        (&profile::ER, HavokSource::Tagfile(None)),
        (&profile::AC6, HavokSource::Tagfile(None)),
    ];
    for (profile, source) in files {
        let mut document = document(profile, source);
        // A variant points at an hkReferencedObject, which a skeleton is and a bone isn't
        let bone = document.objects.create("hkaBone").unwrap();
        let root = document.root;
        document.objects[root].list_mut::<Record>("namedVariants").unwrap()[0].set("variant", bone).unwrap();
        let error = document.write().unwrap_err().to_string();
        assert!(error.contains("can't point at a hkaBone"), "{error}");
    }
}

/// The counts of these arrays are 16-bit in a packfile.
#[test]
fn arrays_that_are_too_long_for_their_count_are_not_written() {
    let write = |length: usize| {
        let mut objects = ObjectGraph::new(profile::DS3.registry());
        let root = objects.create("hknpConvexPolytopeShape").unwrap();
        objects[root].set("indices", vec![7u8; length]).unwrap();
        let (info, source) = (HavokFileInfo::default(), HavokSource::Packfile(None));
        HavokDocument { profile: &profile::DS3, info, objects, root, compendium: None, source }.write()
    };
    let read = HavokDocument::read(&write(65535).unwrap(), &profile::DS3, None).unwrap();
    assert_eq!(read.root().list::<u8>("indices").unwrap(), [7; 65535]);
    assert!(write(65536).is_err());
}

#[test]
fn a_registry_of_32_bit_files_needs_a_source() {
    // The header of a new packfile is a 64-bit one, and DS1's structs have no room for its pointers
    assert!(document(&profile::DS1, HavokSource::Packfile(None)).write().is_err());
}

#[test]
fn games_of_one_sdk_have_different_fields() {
    let binding = |profile: &'static sb_havok::HavokProfile| profile.registry().get("hkaAnimationBinding").unwrap();
    assert!(file::has_field(binding(&profile::DES), "m_floatTrackToFloatSlotIndices"));
    assert!(!file::has_field(binding(&profile::DES_51), "floatTrackToFloatSlotIndices"));
}

/// AC6's ACL-compressed animations point at an array instead of an object. C# reads such a file, but can't write it.
#[test]
fn pointers_to_arrays_can_be_read() {
    let data = std::fs::read("tests/fixtures/pointer_to_array.hkx").unwrap();
    let document = HavokDocument::read(&data, &profile::AC6, None).unwrap();
    let mut found = 0;
    for (_, object) in document.objects.iter() {
        if let Some(Value::PointedValues(items)) = object.get("pSerializedCompressedTracks") {
            assert_eq!(items.len(), 1);
            found += 1;
        }
    }
    assert_eq!(found, 1);
    let error = document.write().unwrap_err().to_string();
    assert!(error.contains("a pointer to values that aren't objects"), "{error}");
}

#[test]
fn members_that_are_not_serialized_keep_their_bytes() {
    let objects = ObjectGraph::new(profile::DS3.registry());
    let mut edge = objects.new_record("hkaiNavMesh::Edge").unwrap();
    assert_eq!(edge.unserialized("paddingByte"), Some(&[][..]));
    edge.set_unserialized("paddingByte", &[7]).unwrap();
    assert_eq!(edge.unserialized("paddingByte"), Some(&[7][..]));
    edge.set_unserialized("paddingByte", &[0]).unwrap();
    assert_eq!(edge.unserialized("paddingByte"), Some(&[][..]));

    assert!(edge.set_unserialized("paddingByte", &[1, 2]).is_err());
    assert!(edge.set_unserialized("flags", &[1]).is_err());
    assert_eq!(edge.unserialized("flags"), None);
}
