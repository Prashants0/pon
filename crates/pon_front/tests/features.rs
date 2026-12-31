//! Small programs, one per line, for what types, lifetimes and traits can do. In `features/*.txt`
//! every line is `EXPECTED | SOURCE` as in `verdicts.txt`. rustc must agree on each, and those that
//! both accept must do the same.
mod common;
use common::*;

// Not a counted array, so that two branches can add tables without a conflict.
const FILES: &[(&str, &str)] = &[
    ("put_off", include_str!("features/put_off.txt")),
    ("defaults", include_str!("features/defaults.txt")),
    ("self_types", include_str!("features/self_types.txt")),
    ("defaults2", include_str!("features/defaults2.txt")),
    ("byte_patterns", include_str!("features/byte_patterns.txt")),
    ("special_bounds", include_str!("features/special_bounds.txt")),
    ("own_deref", include_str!("features/own_deref.txt")),
    ("common_pointers", include_str!("features/common_pointers.txt")),
    ("constant_patterns", include_str!("features/constant_patterns.txt")),
    ("names_in_functions", include_str!("features/names_in_functions.txt")),
    ("result_alias", include_str!("features/result_alias.txt")),
    ("checked_twice", include_str!("features/checked_twice.txt")),
    ("open_errors", include_str!("features/open_errors.txt")),
    ("array_length", include_str!("features/array_length.txt")),
    ("adapters", include_str!("features/adapters.txt")),
    ("generic_constants", include_str!("features/generic_constants.txt")),
    ("same_methods", include_str!("features/same_methods.txt")),
    ("private_generic", include_str!("features/private_generic.txt")),
    ("function_values_std", include_str!("features/function_values_std.txt")),
    ("dense_programs", include_str!("features/dense_programs.txt")),
    ("constants_within", include_str!("features/constants_within.txt")),
    ("upcasting", include_str!("features/upcasting.txt")),
    ("max_of_references", include_str!("features/max_of_references.txt")),
    ("phantom_data", include_str!("features/phantom_data.txt")),
    ("result_alias_import", include_str!("features/result_alias_import.txt")),
    ("deref_bounds", include_str!("features/deref_bounds.txt")),
    ("impl_in_traits", include_str!("features/impl_in_traits.txt")),
    ("late_types", include_str!("features/late_types.txt")),
    ("late_errors", include_str!("features/late_errors.txt")),
    ("closure_objects", include_str!("features/closure_objects.txt")),
    ("called_through", include_str!("features/called_through.txt")),
    ("objects_in_cells", include_str!("features/objects_in_cells.txt")),
    ("bounds_in_aliases", include_str!("features/bounds_in_aliases.txt")),
    ("inner_hidden", include_str!("features/inner_hidden.txt")),
    ("names_as_functions", include_str!("features/names_as_functions.txt")),
    ("hidden_twice", include_str!("features/hidden_twice.txt")),
    ("written_parse", include_str!("features/written_parse.txt")),
    ("unsized_in_objects", include_str!("features/unsized_in_objects.txt")),
    ("functions_in_constants", include_str!("features/functions_in_constants.txt")),
    ("kept_references", include_str!("features/kept_references.txt")),
    ("never", include_str!("features/never.txt")),
    ("traits_in_functions", include_str!("features/traits_in_functions.txt")),
    ("lasting_closures", include_str!("features/lasting_closures.txt")),
    ("closures_in_cells", include_str!("features/closures_in_cells.txt")),
    ("guards", include_str!("features/guards.txt")),
    ("never_values", include_str!("features/never_values.txt")),
    ("self_in_headers", include_str!("features/self_in_headers.txt")),
    ("constant_ranges", include_str!("features/constant_ranges.txt")),
    ("never_pointers", include_str!("features/never_pointers.txt")),
    ("uses_through", include_str!("features/uses_through.txt")),
    ("cell_parts", include_str!("features/cell_parts.txt")),
    ("control_flow", include_str!("features/control_flow.txt")),
    ("guards_and_ranges", include_str!("features/guards_and_ranges.txt")),
    ("not_indexed", include_str!("features/not_indexed.txt")),
    ("functions_in_constants_more", include_str!("features/functions_in_constants_more.txt")),
    ("broken_types", include_str!("features/broken_types.txt")),
    ("owning_constants", include_str!("features/owning_constants.txt")),
    ("common_references", include_str!("features/common_references.txt")),
    ("types_by_need", include_str!("features/types_by_need.txt")),
    ("functions_as_values", include_str!("features/functions_as_values.txt")),
    ("taken_apart_later", include_str!("features/taken_apart_later.txt")),
    ("other_operand", include_str!("features/other_operand.txt")),
    ("always_fails_library", include_str!("features/always_fails_library.txt")),
    ("open_iterators", include_str!("features/open_iterators.txt")),
    ("said_by_results", include_str!("features/said_by_results.txt")),
    ("behind_at", include_str!("features/behind_at.txt")),
    ("open_operands", include_str!("features/open_operands.txt")),
    ("own_get_beside_lists", include_str!("features/own_get_beside_lists.txt")),
    ("always_fails_shortcuts", include_str!("features/always_fails_shortcuts.txt")),
    ("arrays_by_pattern", include_str!("features/arrays_by_pattern.txt")),
    ("methods_as_functions", include_str!("features/methods_as_functions.txt")),
    ("fault_elsewhere", include_str!("features/fault_elsewhere.txt")),
    ("whole_programs", include_str!("features/whole_programs.txt")),
    ("families", include_str!("features/families.txt")),
    ("families_bounds", include_str!("features/families_bounds.txt")),
    ("alias_blocks", include_str!("features/alias_blocks.txt")),
    ("closures_within", include_str!("features/closures_within.txt")),
    ("type_sizes", include_str!("features/type_sizes.txt")),
    ("never_returns", include_str!("features/never_returns.txt")),
    ("fields_above", include_str!("features/fields_above.txt")),
    ("ordinary_code", include_str!("features/ordinary_code.txt")),
    ("question_on_flow", include_str!("features/question_on_flow.txt")),
    ("ref_of_ref_values", include_str!("features/ref_of_ref_values.txt")),
    ("programs_more", include_str!("features/programs_more.txt")),
    ("result_own", include_str!("features/result_own.txt")),
    ("families_where", include_str!("features/families_where.txt")),
    ("families_ends", include_str!("features/families_ends.txt")),
    ("dyn_of_lives", include_str!("features/dyn_of_lives.txt")),
    ("builtin_comparisons", include_str!("features/builtin_comparisons.txt")),
    ("objects_lives", include_str!("features/objects_lives.txt")),
    ("with_defaults", include_str!("features/with_defaults.txt")),
    ("empty_types", include_str!("features/empty_types.txt")),
    ("uses_lives", include_str!("features/uses_lives.txt")),
    ("borrowed_subjects", include_str!("features/borrowed_subjects.txt")),
    ("sized_self", include_str!("features/sized_self.txt")),
    ("numbered_fields", include_str!("features/numbered_fields.txt")),
    ("open_arms", include_str!("features/open_arms.txt")),
    ("own_first", include_str!("features/own_first.txt")),
    ("capacity", include_str!("features/capacity.txt")),
    ("hashers", include_str!("features/hashers.txt")),
    ("lent_constants", include_str!("features/lent_constants.txt")),
    ("any", include_str!("features/any.txt")),
    ("library2", include_str!("features/library2.txt")),
    // Not in the folder: `changed.rs` makes its programs from what is there, and with these it comes to an old fault of macros,
    // which the work on macros repairs.
    ("watched", include_str!("watched.txt")),
    ("projections", include_str!("features/projections.txt")),
    ("goes_away", include_str!("features/goes_away.txt")),
    ("as_values", include_str!("features/as_values.txt")),
    ("unnamed", include_str!("features/unnamed.txt")),
    ("indexed", include_str!("features/indexed.txt")),
    ("let_go", include_str!("features/let_go.txt")),
    ("ways", include_str!("features/ways.txt")),
    ("asked_calls", include_str!("features/asked_calls.txt")),
    ("used_up", include_str!("features/used_up.txt")),
    ("seen", include_str!("features/seen.txt")),
    ("other_names", include_str!("features/other_names.txt")),
    ("said_twice", include_str!("features/said_twice.txt")),
    ("own_in_lists", include_str!("features/own_in_lists.txt")),
    ("well_formed", include_str!("features/well_formed.txt")),
    ("asks_more", include_str!("features/asks_more.txt")),
    ("discarded", include_str!("features/discarded.txt")),
    ("demands", include_str!("features/demands.txt")),
    ("fail_closed", include_str!("features/fail_closed.txt")),
    ("named_places", include_str!("features/named_places.txt")),
    ("borrowed_operands", include_str!("features/borrowed_operands.txt")),
    ("kept_static", include_str!("features/kept_static.txt")),
    ("callbacks", include_str!("features/callbacks.txt")),
    ("dyn_loops", include_str!("features/dyn_loops.txt")),
    ("variance", include_str!("features/variance.txt")),
    ("written_lives", include_str!("features/written_lives.txt")),
    ("hidden_lives", include_str!("features/hidden_lives.txt")),
    ("kept", include_str!("features/kept.txt")),
    ("lives_with", include_str!("features/lives_with.txt")),
    ("only_for", include_str!("features/only_for.txt")),
    ("const_drop", include_str!("features/const_drop.txt")),
    ("mut_dyn", include_str!("features/mut_dyn.txt")),
    ("asked", include_str!("features/asked.txt")),
    ("lives", include_str!("features/lives.txt")),
    ("generics", include_str!("features/generics.txt")), ("closures", include_str!("features/closures.txt")),
    ("hidden", include_str!("features/hidden.txt")), ("impls", include_str!("features/impls.txt")),
    ("functions", include_str!("features/functions.txt")), ("iterators", include_str!("features/iterators.txt")), ("texts", include_str!("features/texts.txt")),
    ("layouts", include_str!("features/layouts.txt")), ("numbers", include_str!("features/numbers.txt")), ("convert", include_str!("features/convert.txt")),
    ("sorting", include_str!("features/sorting.txt")), ("math", include_str!("features/math.txt")), ("cases", include_str!("features/cases.txt")),
    ("shown", include_str!("features/shown.txt")),
    ("access", include_str!("features/access.txt")),
    ("structs", include_str!("features/structs.txt")),
    ("constants", include_str!("features/constants.txt")),
    ("btree", include_str!("features/btree.txt")),
    ("references", include_str!("features/references.txt")),
    ("btree_set", include_str!("features/btree_set.txt")),
    ("hash", include_str!("features/hash.txt")),
    ("bounds", include_str!("features/bounds.txt")),
    ("heap", include_str!("features/heap.txt")),
    ("deque", include_str!("features/deque.txt")),
    ("inner", include_str!("features/inner.txt")),
    ("bool", include_str!("features/bool.txt")),
    ("star", include_str!("features/star.txt")),
    ("box", include_str!("features/box.txt")),
    ("lists", include_str!("features/lists.txt")),
    ("pointers", include_str!("features/pointers.txt")),
    ("pointer_traits", include_str!("features/pointer_traits.txt")),
    ("question", include_str!("features/question.txt")),
    ("panics", include_str!("features/panics.txt")),
    ("returned", include_str!("features/returned.txt")),
    ("fits", include_str!("features/fits.txt")),
    ("declared_bounds", include_str!("features/declared_bounds.txt")),
    ("kept_closures", include_str!("features/kept_closures.txt")),
    ("open_operators", include_str!("features/open_operators.txt")),
    ("literals", include_str!("features/literals.txt")),
    ("early", include_str!("features/early.txt")),
    ("compared", include_str!("features/compared.txt")),
    ("elided", include_str!("features/elided.txt")),
    ("by_star", include_str!("features/by_star.txt")),
    ("ambiguous", include_str!("features/ambiguous.txt")),
    ("ends", include_str!("features/ends.txt")),
    ("uses", include_str!("features/uses.txt")),
    ("alone", include_str!("features/alone.txt")),
    ("objects", include_str!("features/objects.txt")),
    ("objects2", include_str!("features/objects2.txt")),
    ("clones", include_str!("features/clones.txt")),
    ("objects3", include_str!("features/objects3.txt")),
    ("keeps", include_str!("features/keeps.txt")),
    ("changed2", include_str!("features/changed2.txt")),
    ("late", include_str!("features/late.txt")),
    ("left_early", include_str!("features/left_early.txt")),
    ("never_ends", include_str!("features/never_ends.txt")),
    ("guard_bindings", include_str!("features/guard_bindings.txt")),
    ("guard_places", include_str!("features/guard_places.txt")),
    ("right_sides", include_str!("features/right_sides.txt")),
    ("index_for_all", include_str!("features/index_for_all.txt")),
    ("trait_lives", include_str!("features/trait_lives.txt")),
    ("dyn_lives", include_str!("features/dyn_lives.txt")),
    ("names", include_str!("features/names.txt")),
    ("sorted_chunks", include_str!("features/sorted_chunks.txt")),
    ("found3", include_str!("features/found3.txt")),
    ("compared_mut", include_str!("features/compared_mut.txt")),
    ("no_bytes", include_str!("features/no_bytes.txt")),
    ("failed_numbers", include_str!("features/failed_numbers.txt")),
    ("labels", include_str!("features/labels.txt")),
    ("drops", include_str!("features/drops.txt")),
    ("drops_library", include_str!("features/drops_library.txt")),
    ("casts_named", include_str!("features/casts_named.txt")),
    ("casts_open", include_str!("features/casts_open.txt")),
    ("constants_trait", include_str!("features/constants_trait.txt")),
    ("const_fn", include_str!("features/const_fn.txt")),
    ("statics", include_str!("features/statics.txt")),
    ("drops_places", include_str!("features/drops_places.txt")),
    ("modules", include_str!("features/modules.txt")),
    ("const_mut", include_str!("features/const_mut.txt")),
    ("nested", include_str!("features/nested.txt")),
    ("empty_impls", include_str!("features/empty_impls.txt")),
    ("parameters", include_str!("features/parameters.txt")),
    ("hiding", include_str!("features/hiding.txt")),
    ("same_names", include_str!("features/same_names.txt")),
    ("repeats", include_str!("features/repeats.txt")),
    ("for_tests", include_str!("features/for_tests.txt")),
    ("modules_library", include_str!("features/modules_library.txt")),
    ("attributes", include_str!("features/attributes.txt")),
    ("attributes2", include_str!("features/attributes2.txt")),
    ("built_in", include_str!("features/built_in.txt")),
    ("conditions", include_str!("features/conditions.txt")),
    ("repr", include_str!("features/repr.txt")),
    ("macro_items", include_str!("features/macro_items.txt")),
    ("macro_names", include_str!("features/macro_names.txt")),
    ("made_formats", include_str!("features/made_formats.txt")),
    ("unread_literals", include_str!("features/unread_literals.txt")),
    ("boxed_lists", include_str!("features/boxed_lists.txt")),
    ("text_behind", include_str!("features/text_behind.txt")),
    ("casts_slices", include_str!("features/casts_slices.txt")),
    ("shared", include_str!("features/shared.txt")),
    ("taken_names", include_str!("features/taken_names.txt")),
    ("for_tests2", include_str!("features/for_tests2.txt")),
    ("for_tests3", include_str!("features/for_tests3.txt")),
    ("clashes", include_str!("features/clashes.txt")),
    ("drop_order", include_str!("features/drop_order.txt")),
    ("constants_lives", include_str!("features/constants_lives.txt")),
    ("promised", include_str!("features/promised.txt")),
    ("const_references", include_str!("features/const_references.txt")),
    ("const_temporaries", include_str!("features/const_temporaries.txt")),
    ("const_bodies", include_str!("features/const_bodies.txt")),
    ("twice", include_str!("features/twice.txt")),
    ("written_types", include_str!("features/written_types.txt")),
    ("typed_patterns", include_str!("features/typed_patterns.txt")),
    ("open_receivers", include_str!("features/open_receivers.txt")),
    ("through_references", include_str!("features/through_references.txt")),
    ("empty_lists", include_str!("features/empty_lists.txt")),
    ("const_operators", include_str!("features/const_operators.txt")),
    ("cloned_iterators", include_str!("features/cloned_iterators.txt")),
    ("too_big", include_str!("features/too_big.txt")),
    ("supertraits", include_str!("features/supertraits.txt")),
    ("breaks", include_str!("features/breaks.txt")),
    ("cells_in_constants", include_str!("features/cells_in_constants.txt")),
    ("compared_dyn", include_str!("features/compared_dyn.txt")),
    ("long_paths", include_str!("features/long_paths.txt")),
    ("lasting_constants", include_str!("features/lasting_constants.txt")),
    ("clone_bounds", include_str!("features/clone_bounds.txt")),
    ("used_up_by_loops", include_str!("features/used_up_by_loops.txt")),
    ("changed_programs", include_str!("features/changed_programs.txt")),
    ("sizes_in_headers", include_str!("features/sizes_in_headers.txt")),
    ("kept_for_ever", include_str!("features/kept_for_ever.txt")),
    ("private_in_constants", include_str!("features/private_in_constants.txt")),
    ("threads", include_str!("features/threads.txt")),
    ("locks", include_str!("features/locks.txt")),
    ("items_in_functions", include_str!("features/items_in_functions.txt")),
    ("always_fails", include_str!("features/always_fails.txt")),
    ("always_allowed", include_str!("features/always_allowed.txt")),
    ("lent_for_ever", include_str!("features/lent_for_ever.txt")),
    ("names_in_blocks", include_str!("features/names_in_blocks.txt")),
    ("known_variables", include_str!("features/known_variables.txt")),
    ("known_operations", include_str!("features/known_operations.txt")),
    ("functions_in_arms", include_str!("features/functions_in_arms.txt")),
    ("macros_in_blocks", include_str!("features/macros_in_blocks.txt")),
    ("always_fails_parts", include_str!("features/always_fails_parts.txt")),
    ("always_fails_sizes", include_str!("features/always_fails_sizes.txt")),
    ("always_fails_layout", include_str!("features/always_fails_layout.txt")),
    ("allowed", include_str!("features/allowed.txt")),
    ("always_fails_ways", include_str!("features/always_fails_ways.txt")),
    ("blocks_with_items", include_str!("features/blocks_with_items.txt")),
    ("const_functions", include_str!("features/const_functions.txt")),
    ("lint_levels", include_str!("features/lint_levels.txt")),
    ("behind_parameters", include_str!("features/behind_parameters.txt")),
    ("lint_scopes", include_str!("features/lint_scopes.txt")),
    ("range_ends", include_str!("features/range_ends.txt")),
    ("own_deref_types", include_str!("features/own_deref_types.txt")),
];

#[test]
fn regressions() {
    assert!(have_rustc(), "regressions require rustc");
    assert_eq!(disagreements("regressions", include_str!("features/regressions.txt")), 0);
}

#[test]
#[ignore = "subset for quick.sh"]
fn quick_math() {
    assert!(have_rustc(), "quick_math requires rustc");
    assert_eq!(disagreements("math", include_str!("features/math.txt")), 0);
}

/// As much as the compiler gives its threads.
const STACK: usize = 8 << 20;
#[test]
fn features_agree_with_rustc() {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let some = || {
        let mut wrong = 0;
        while let Some((name, text)) = FILES.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            // ONLY=modules looks at one table.
            if std::env::var("ONLY").is_ok_and(|o| o != *name) { continue }
            wrong += disagreements(name, text)
        }
        wrong
    };
    let wrong: u32 = std::thread::scope(|s| [(); 3].map(|_| std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, some).unwrap()).map(|t| t.join().unwrap()).iter().sum());
    assert_eq!(wrong, 0);
}
fn disagreements(name: &str, text: &str) -> u32 {
    let mut wrong = 0;
    let (mut srcs, mut wants) = (vec![], vec![]);
    for l in text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with("//")) {
        let (want, src) = l.split_once(" | ").expect(l);
        let mut src = src.replace("\\N", "\n");
        if !src.contains("fn main") { src += "\nfn main() {}\n" }
        srcs.push(src);
        wants.push(want);
    }
    assert!(srcs.len() > 3, "{name}.txt has lost its rows");
    let ours: Vec<_> = srcs.iter().map(|s| compile(s)).collect();
    for ((src, want), ours) in srcs.iter().zip(&wants).zip(&ours) {
        let got = match ours { Ok(_) => "ok", Err(d) => d[0].code };
        if got != want.trim_start_matches("rust ") { eprintln!("expected {want}, got {got}: {src:?}\n{:?}", ours.as_ref().err()); wrong += 1 }
    }
    if !have_rustc() { return wrong }
    let dir = temp_dir(&format!("features_{name}"));
    let (mut runs, mut alone) = (vec![], vec![]);
    let fine = |want: &str| want == "ok" || want.starts_with("rust ");
    // Some errors only come when rustc makes the functions.
    let mut early = rustc_rejects(&srcs, &dir);
    let left: Vec<usize> = (0..srcs.len()).filter(|&i| early[i].is_none() && !fine(wants[i])).collect();
    let late = rustc_rejects_late(&left.iter().map(|&i| srcs[i].clone()).collect::<Vec<_>>(), &dir);
    for (i, e) in left.into_iter().zip(late) { early[i] = e }
    for (((src, want), ours), theirs) in srcs.iter().zip(&wants).zip(ours).zip(early) {
        let fine = fine(want);
        // All rows are modules of one crate there, and an `impl PartialEq<S> for Option<i32>` in one row leaves the types of
        // `vec![Some(1)] == vec![]` open in another. By itself that row is fine.
        let by_itself = fine && theirs.is_some() && rustc_builds(src, &dir);
        let theirs = theirs.filter(|_| !by_itself);
        if fine != (theirs.is_none() && (fine || rustc_builds(src, &dir))) { eprintln!("we say {want}, rustc says {theirs:?}: {src:?}"); wrong += 1 }
        if let (Ok(p), None) = (ours, theirs) {
            let end = run(&p, "main", 50_000_000);
            // Programs with threads and locks run in programs.py.
            if end.1 != End::GaveUp || !src.contains("thread") && !src.contains("std::sync") { if by_itself { &mut alone } else { &mut runs }.push((src.clone(), end)) }
        }
    }
    let mut theirs = rustc_run_all(&runs.iter().map(|r| r.0.clone()).collect::<Vec<_>>(), &dir);
    theirs.extend(alone.iter().flat_map(|r| rustc_run_all(std::slice::from_ref(&r.0), &dir)));
    for ((src, ours), theirs) in runs.iter().chain(&alone).zip(&theirs) {
        // What fails in an `index` of a program itself, rustc reports where that is called.
        if let (true, (a, End::Panic(.., m)), (b, End::Panic(.., n))) = (src.contains("Index<"), ours, theirs) && a == b && m == n { continue }
        if ours.0 != theirs.0 || !same_end(&ours.1, &theirs.1) { eprintln!("{src}\n  ours:  {ours:?}\n  rustc: {theirs:?}"); wrong += 1 }
    }
    wrong
}

/// Rows as in the other tables, but of what `pon test` and `rustc --test` say. And all others that have something only for tests
/// and are fine without it must be fine with it too, unless rustc refuses that.
#[test]
fn with_tests() {
    assert!(have_rustc());
    let rows = include_str!("features/with_tests.txt").lines().filter(|l| !l.is_empty() && !l.starts_with("//")).map(|l| l.split_once(" | ").expect(l));
    let (mut wants, mut srcs): (Vec<_>, Vec<_>) = rows.map(|(want, src)| (Some(want), src.replace("\\N", "\n"))).unzip();
    let more = [include_str!("features/macro_tokens.txt"), include_str!("features/macros.txt"), include_str!("features/macro_items.txt")];
    for l in FILES.iter().map(|f| f.1).chain(more).flat_map(str::lines) {
        if let Some(src) = l.strip_prefix("ok | ") && src.contains("cfg(test)") && src.contains("fn main") { srcs.push(src.replace("\\N", "\n")); wants.push(None) }
    }
    let mut wrong = 0;
    for ((src, want), theirs) in srcs.iter().zip(&wants).zip(rustc_test_rejects(&srcs, &temp_dir("features_with_tests"))) {
        let ours = compile_for_tests(src);
        let got = match &ours { Ok(_) => "ok", Err(d) => d[0].code };
        let fine = match want {
            Some(want) => got == want.trim_start_matches("rust ") && theirs.is_none() == (*want == "ok" || want.starts_with("rust ")),
            None => ours.is_ok() == theirs.is_none(),
        };
        if !fine { eprintln!("expected {want:?}, got {got}, rustc says {theirs:?}: {src:?}\n{:?}", ours.err()); wrong += 1 }
    }
    assert_eq!(wrong, 0);
}

// Not in FILES: two tests of one table would write to the same folder.
#[test]
fn macros() {
    assert!(have_rustc());
    assert_eq!(disagreements("macros", include_str!("features/macros.txt")), 0);
}

#[test]
fn macro_tokens() {
    assert!(have_rustc());
    assert_eq!(in_parts("macro_tokens", include_str!("features/macro_tokens.txt")), 0);
}

#[test]
fn macro_pairs() {
    assert!(have_rustc());
    assert_eq!(in_parts("macro_pairs", include_str!("features/macro_pairs.txt")), 0);
}

/// A long table, three parts of it at a time.
fn in_parts(name: &str, text: &str) -> u32 {
    let rows: Vec<_> = text.lines().collect();
    std::thread::scope(|s| {
        let parts: Vec<_> = (0..3).map(|k| {
            let part = rows.iter().skip(k).step_by(3).copied().collect::<Vec<_>>().join("\n");
            std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, move || disagreements(&format!("{name}_{k}"), &part)).unwrap()
        }).collect();
        parts.into_iter().map(|t| t.join().unwrap()).sum()
    })
}

#[test]
fn macro_helpers() {
    assert!(have_rustc());
    assert_eq!(disagreements("macro_helpers", include_str!("features/macro_helpers.txt")), 0);
}

#[test]
fn io_traits() {
    assert!(have_rustc());
    assert_eq!(disagreements("io_traits", include_str!("features/io_traits.txt")), 0);
}

#[test]
fn paths() {
    assert!(have_rustc());
    assert_eq!(disagreements("paths", include_str!("features/paths.txt")), 0);
}

#[test]
fn net() {
    assert!(have_rustc());
    assert_eq!(disagreements("net", include_str!("features/net.txt")), 0);
}

#[test]
fn durations() {
    assert!(have_rustc());
    assert_eq!(disagreements("durations", include_str!("features/durations.txt")), 0);
}

#[test]
fn commands() {
    assert!(have_rustc());
    assert_eq!(disagreements("commands", include_str!("features/commands.txt")), 0);
}

#[test]
fn borrow() {
    assert!(have_rustc());
    assert_eq!(disagreements("borrow", include_str!("features/borrow.txt")), 0);
}

#[test]
fn str_slice_vec() {
    assert!(have_rustc());
    assert_eq!(disagreements("str_slice_vec", include_str!("features/str_slice_vec.txt")), 0);
}

#[test]
fn hunt() {
    assert_eq!(disagreements("hunt", include_str!("features/hunt.txt")), 0);
}
