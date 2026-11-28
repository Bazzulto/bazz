//! Tests for the headers: bases of classes and interfaces, inheritance
//! cycles, and `where` constraints.

use crate::tests::{codes, rendered, script_codes};

#[test]
fn a_class_has_one_base_class_first_and_interfaces_after_it() {
    let declarations =
        "interface INamed { }\ninterface ISized { }\nclass Base { }\nclass Other { }\n";
    let ok: [&str; 0] = [];
    let check = |line: &str| script_codes(&format!("{declarations}{line}\n"));
    assert_eq!(check("class A : Base, INamed, ISized { }"), ok);
    assert_eq!(check("class A : INamed, ISized { }"), ok);
    assert_eq!(check("interface IThing : INamed, ISized { }"), ok);
    assert_eq!(check("class A : Base, Other { }"), ["E0042"]);
    assert_eq!(check("interface IThing : INamed, Base { }"), ["E0042"]);
    assert_eq!(check("class A : Int { }"), ["E0042"]);
    assert_eq!(check("class A : Missing { }"), ["E0010"]);
}

#[test]
fn a_second_base_class_reads_well() {
    assert_eq!(
        rendered(&[(
            "main.bazz",
            "class Base { }\nclass Other { }\nclass A : Base, Other { }\n"
        )]),
        "\
error[E0042]: `Other` is a class, but only the first base can be a class
 --> main.bazz:3:17
  |
3 | class A : Base, Other { }
  |                 ^^^^^ a class has one base class at most, and it comes first
  |
  = help: put `Other` first, or name an interface here
"
    );
}

#[test]
fn an_inheritance_cycle_is_e0041_and_reported_once() {
    assert_eq!(
        rendered(&[("main.bazz", "class A : B { }\nclass B : A { }\n")]),
        "\
error[E0041]: `A` inherits from itself: A -> B -> A
 --> main.bazz:1:7
  |
1 | class A : B { }
  |       ^ this class is part of an inheritance cycle
  |
  = help: change one of the bases, so that none of them leads back here
"
    );
    assert_eq!(script_codes("class A : A { }\n"), ["E0041"]);
    assert_eq!(
        script_codes("interface IA : IB { }\ninterface IB : IC { }\ninterface IC : IA { }\n"),
        ["E0041"]
    );
}

#[test]
fn bases_resolve_across_files_and_namespaces() {
    let files = [
        (
            "Animals/Dog.bazz",
            "namespace Animals\n\nimport Pets\n\npublic class Dog : Pet { }\n",
        ),
        (
            "Pets/Pet.bazz",
            "namespace Pets\n\npublic class Pet { }\nfunction F() { }\n",
        ),
    ];
    assert_eq!(codes(&files), [] as [&str; 0]);
}

#[test]
fn a_constraint_names_an_interface_of_an_own_type_parameter() {
    let declarations = "interface IHasArea { }\nclass Shape { }\n";
    let check = |line: &str| script_codes(&format!("{declarations}{line}\n"));
    assert_eq!(
        check("function F<T>(a: T) where T : IHasArea { }"),
        [] as [&str; 0]
    );
    assert_eq!(
        check("class Box<T> where T : IHasArea { }"),
        [] as [&str; 0]
    );
    assert_eq!(check("function F<T>(a: T) where T : Shape { }"), ["E0038"]);
    assert_eq!(check("function F<T>(a: T) where T : Int { }"), ["E0038"]);
    assert_eq!(check("function F<T, U>(a: T) where T : U { }"), ["E0038"]);
    // A method's `where` names only the method's own type parameters.
    assert_eq!(
        check("class Box<T> {\n  function F<U>() where T : IHasArea { }\n}"),
        ["E0010"]
    );
    assert_eq!(
        check("function F<T>(a: T) where U : IHasArea { }"),
        ["E0010"]
    );
    assert_eq!(check("class Box<T> where T : Missing { }"), ["E0010"]);
}
