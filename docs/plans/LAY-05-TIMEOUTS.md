# LAY-05 / A11b historical timeout inventory

Prepared from the retained A11 final logs; this is an inventory only, not a rerun or classification. All 43 remain unresolved. Historical source coordinates can have moved or the code can have changed; re-identify each mutation against the current tree before running it in isolation. Do not count timeout as caught or equivalent.

The tsubo final run covered `tree.rs` and `wrap.rs` with all tsubo tests (22s auto test timeout). The toolkit final run covered `layout.rs` with `box-model,alloc,check-layout`, `--lib --test walks_agree`, `ORACLE_CASES=3000` (20s auto test timeout). See A11 in `AUDIT.md`. These records are associated with the A11 work in `b41e11f` and `41c5f8b`; they are not current-tree line numbers.

Retained sources: `/tmp/sumie/a11-mut-final.log` SHA-256 `388acfd4f366725ac90e18e8433b4f803af4566b2947f486b22d9fdd7b7381ec`; `/tmp/sumie/a11-mut-ui-final.log` SHA-256 `36a0a7f396b6fedb7197bc73ee5ddbbff6bd16e6733018fd7b3fe7b780918fde`. Source logs are machine-local; verbatim timeout records follow so the inventory survives their removal.

## Tsubo: 32 unresolved

```text

TIMEOUT  crates/tsubo/src/tree.rs:478:47: replace || with && in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:478:41: replace <= with > in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:483:21: replace > with < in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:483:35: replace - with + in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:483:35: replace - with / in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:483:70: replace < with == in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:485:19: replace -= with /= in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:491:14: replace > with >= in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:558:9: replace <impl Cells for Kids<'_, T>>::placed -> Option<(u32, u32)> with None in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:251:5: replace free_run -> Option<u32> with None in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:252:73: replace || with && in free_run in 2s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:252:94: replace == with != in free_run in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:252:80: replace & with | in free_run in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:252:80: replace & with ^ in free_run in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:300:9: replace Spans<Id>::pending -> bool with true in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:302:29: replace > with == in Spans<Id>::pending in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:302:29: replace > with >= in Spans<Id>::pending in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:307:9: replace Spans<Id>::begin_row with () in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:310:23: replace == with != in Spans<Id>::begin_row in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:321:20: replace -= with /= in Spans<Id>::begin_row in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:517:18: replace < with <= in FlowGrow::solve in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:518:27: replace + with * in FlowGrow::solve in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:522:26: replace - with + in FlowGrow::solve in 0s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:522:26: replace - with / in FlowGrow::solve in 0s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:888:9: replace Wrap::line -> bool with true in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:893:32: delete ! in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:906:21: replace > with == in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:906:21: replace > with < in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:949:34: replace && with || in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:949:30: replace > with >= in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:959:23: replace += with *= in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:991:22: replace > with < in Wrap::line in 1s build + 22s test
```

## Toolkit: 11 unresolved

```text

TIMEOUT  crates/fusuma-ui/src/layout.rs:57:9: replace <impl Cells for Kids<'_, N>>::first -> Option<u16> with Some(0) in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:57:9: replace <impl Cells for Kids<'_, N>>::first -> Option<u16> with Some(1) in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:62:9: replace <impl Cells for Kids<'_, N>>::after -> Option<u16> with Some(0) in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:62:9: replace <impl Cells for Kids<'_, N>>::after -> Option<u16> with Some(1) in 5s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:116:9: replace <impl Cells for Kids<'_, N>>::placed -> Option<(u32, u32)> with None in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:402:9: replace Tree<N>::first_changed_leaf -> usize with 1 in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:410:9: replace Tree<N>::first_changed_child -> Option<usize> with Some(0) in 5s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:410:9: replace Tree<N>::first_changed_child -> Option<usize> with Some(1) in 5s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:422:9: replace Tree<N>::post_next_changed -> Option<usize> with Some(1) in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:816:9: replace Tree<N>::live -> Option<u16> with Some(0) in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:816:9: replace Tree<N>::live -> Option<u16> with Some(1) in 4s build + 20s test
```
