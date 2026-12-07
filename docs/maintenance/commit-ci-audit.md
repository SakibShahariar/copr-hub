# Commit CI Audit Ledger

Persistent repository-specific record of commit-level CI checks and red-cross investigations.

## How to use this ledger

1. Read this file before auditing commit checks.
2. Check only commits newer than the checkpoint, plus older **red**, **pending**, or explicitly unresolved entries.
3. Record exact commit SHAs and observed results; never infer from missing badges or empty API responses.
4. Preserve failures and append diagnosis, fix, rerun, and final-outcome evidence.
5. Advance the checkpoint only after reviewing the range; carry unresolved entries forward.

## Result meanings

| Result | Meaning |
|---|---|
| **green** | Completed successful check/run directly observed. |
| **red** | Completed failing check/run directly observed. |
| **pending** | Check/run exists but is unfinished. |
| **unavailable** | Available evidence did not expose a result; not a pass or failure. |
| **not applicable** | Workflow configuration confirms no relevant check is triggered. |

## Checkpoint

- Repository: `SakibShahariar/copr-hub`
- Default branch: `main`
- Checkpoint SHA: `c2d16ad8b8af17febce2af947d8e7420322ba75d`
- Initialized: 2026-11-02
- Baseline: latest branch tip queried through combined commit-status endpoint; empty status list recorded as **unavailable**, not green/red. Older history was not retroactively audited during setup.
- Next session: review commits after `c2d16ad8b8af17febce2af947d8e7420322ba75d`, including the test-hardening commit carrying this ledger update.

## Initial baseline

| Commit SHA | Subject | CI result | Checked | Follow-up |
|---|---|---|---|---|
| `cf6d142db537f0bf13a2e098015cbbabad90285d` | Default-branch tip at ledger initialization | unavailable | 2026-11-02 | Combined status lookup returned no entries. Revisit if new run or visible failure evidence appears. |

## Reviewed commits since the previous checkpoint

| Commit SHA | Subject | CI | Date | Workflow run(s) |
|---|---|---|---|---|
| `40d4289dd22ed43c1ee932bc7a03a2104782b4a7` | docs: add persistent commit CI audit ledger | **green** | 2026-11-02 | [41456599107](https://github.com/SakibShahariar/copr-hub/actions/runs/41456599107) |
| `f0a1e3dde5315adb32a0dd1d90d42b460e85605c` | docs: document incremental commit CI auditing | **green** | 2026-11-02 | [41456605056](https://github.com/SakibShahariar/copr-hub/actions/runs/41456605056) |
| `da33d1c9f282ae2bd253176cdf7123a77ff8f1a9` | docs: define issue triage categories | **green** | 2026-11-03 | [41573404861](https://github.com/SakibShahariar/copr-hub/actions/runs/41573404861) |
| `e14ae4be0182c07eebba447497810b4e043f7825` | docs(agents): define administrative commit hygiene | **green** | 2026-11-03 | [41598051449](https://github.com/SakibShahariar/copr-hub/actions/runs/41598051449) |
| `356a1e0e6d11063bfb1a46fbd6fa94715741de2e` | docs(agents): clarify acceptance criteria evidence | **green** | 2026-11-04 | [41864350051](https://github.com/SakibShahariar/copr-hub/actions/runs/41864350051), [42455174461](https://github.com/SakibShahariar/copr-hub/actions/runs/42455174461), [42455174462](https://github.com/SakibShahariar/copr-hub/actions/runs/42455174462) |
| `d66b0bd58abbe1de6a2b7a777f0d694094cc7e2c` | docs: improve Copr Hub README | **green** | 2026-11-08 | [42510920191](https://github.com/SakibShahariar/copr-hub/actions/runs/42510920191) |
| `8639df2e511a35ae6d039cf8a6fa8d2c9c5d51c3` | docs: refine Copr Hub README length | **green** | 2026-11-08 | [42510954764](https://github.com/SakibShahariar/copr-hub/actions/runs/42510954764) |
| `f0834cdc48fcc7be28bff6145855f07190ae0fc1` | docs: streamline Copr Hub feature overview | **green** | 2026-11-08 | [42511490180](https://github.com/SakibShahariar/copr-hub/actions/runs/42511490180) |
| `53568e1df2f21cc88b8cf46b2f09a6d77b94faad` | ui: constrain page content for a cleaner GNOME layout | **green** | 2026-11-12 | [43228309963](https://github.com/SakibShahariar/copr-hub/actions/runs/43228309963) |
| `f019e083e03cd36f1d9ecbbb346d8de0942dba60` | ui: use readable sans-serif typography in the app | **red** | 2026-11-12 | [43228400051](https://github.com/SakibShahariar/copr-hub/actions/runs/43228400051) |
| `b55d350d7179d89f7a28fd46f39c33f8949b368e` | ui(saved): group monitoring and backup preferences | **red** | 2026-11-12 | [43228560507](https://github.com/SakibShahariar/copr-hub/actions/runs/43228560507) |
| `8162394345e315668400b9ed91d969dab9c76cc1` | fix(ui): disambiguate GTK display accessor | **red** | 2026-11-12 | [43228650122](https://github.com/SakibShahariar/copr-hub/actions/runs/43228650122) |
| `e31cf6182ded5bfbbb2b9f7ba98bd5435361828a` | style(saved): format preferences row | **red** | 2026-11-12 | [43228730416](https://github.com/SakibShahariar/copr-hub/actions/runs/43228730416) |
| `1eb12fe1eab4a251391f7fb52f629303f61b3f20` | ui: use adaptive Libadwaita view switcher and toolbar | **red** | 2026-11-12 | [43228826142](https://github.com/SakibShahariar/copr-hub/actions/runs/43228826142) |
| `7c59c47ab4d020e8af898097eae3373f283741d2` | fix(saved): use supported Adw action rows for switches | **red** | 2026-11-12 | [43229052048](https://github.com/SakibShahariar/copr-hub/actions/runs/43229052048) |
| `08ec865137c1d34e552f35a37f06a43899c3cc90` | fix(ui): retain compatible GTK4 application shell | **red** | 2026-11-12 | [43229061450](https://github.com/SakibShahariar/copr-hub/actions/runs/43229061450) |
| `b438e3940e9fc5c7ed3b6ef725c11db67d06582f` | fix(saved): place monitoring status below its preference group | **red** | 2026-11-12 | [43229156662](https://github.com/SakibShahariar/copr-hub/actions/runs/43229156662) |
| `a696c91b8aa8bf2a4f177b2ff9c1f79429e1df3a` | style(saved): format preference row | **green** | 2026-11-12 | [43229315027](https://github.com/SakibShahariar/copr-hub/actions/runs/43229315027) |
| `4eaa0ed930ebbba24d1160fee28ec34a3aedb697` | ui(saved): add a focused empty state and trim redundant copy | **red** | 2026-11-12 | [43229525173](https://github.com/SakibShahariar/copr-hub/actions/runs/43229525173) |
| `e01b77ab5ac4c598bf9635fb94fcf8f3d6dc7675` | fix(saved): format and wrap the empty-state page | **green** | 2026-11-12 | [43229747307](https://github.com/SakibShahariar/copr-hub/actions/runs/43229747307) |
| `9780d267753c2b6a0fe78904aab2485f50a6030c` | feat(installed): add update filter chips | **green** | 2026-11-12 | [43231290653](https://github.com/SakibShahariar/copr-hub/actions/runs/43231290653) |
| `47bcc14867b3ecbc2ee231c7c79912544c0252dd` | style(repositories): group row actions in a popover | **red** | 2026-11-12 | [43231503966](https://github.com/SakibShahariar/copr-hub/actions/runs/43231503966) |
| `fb2d289687234ed015eaef37166ce8d24828f9c3` | fix(repositories): format action popover layout | **green** | 2026-11-12 | [43231693602](https://github.com/SakibShahariar/copr-hub/actions/runs/43231693602) |
| `0ed984a7d17b6c1a3f337cf4a445adf95f4ffc9e` | style(details): modernize project header and actions | **green** | 2026-11-12 | [43231799291](https://github.com/SakibShahariar/copr-hub/actions/runs/43231799291) |
| `ff645c3fab9642bfbe59536d86368697f53b4aa0` | style(repositories): group enabled and disabled entries | **green** | 2026-11-12 | [43231951835](https://github.com/SakibShahariar/copr-hub/actions/runs/43231951835) |
| `02af15228eceb7e08afae8050b842032fc227455` | style(discover): use a compact project search header | **green** | 2026-11-12 | [43232017116](https://github.com/SakibShahariar/copr-hub/actions/runs/43232017116) |
| `3518b38503bfb606a7c1872d5b4bcff0a643a6df` | style(saved): group bulk actions in a menu | **green** | 2026-11-12 | [43232145573](https://github.com/SakibShahariar/copr-hub/actions/runs/43232145573) |
| `6786e2b9a50979ca4961ed3b05bfda39bb58656c` | feat(details): add refresh action and last-checked status | **red** | 2026-11-12 | [43232500254](https://github.com/SakibShahariar/copr-hub/actions/runs/43232500254) |
| `d5a4cd06376cb10b3a96d352c6bd4401f3033d71` | style(installed): highlight available package updates | **red** | 2026-11-12 | [43232579432](https://github.com/SakibShahariar/copr-hub/actions/runs/43232579432) |
| `3162168d2c8d02fa33fb57a98162b0ebfeca5326` | fix(details): format refresh action | **red** | 2026-11-12 | [43232992297](https://github.com/SakibShahariar/copr-hub/actions/runs/43232992297) |
| `2a96076780ddc8b4802832c03387daee95482e94` | fix(details): preserve URL validation return type | **green** | 2026-11-12 | [43233244021](https://github.com/SakibShahariar/copr-hub/actions/runs/43233244021) |
| `e3a65b60e15c24f57a3f21da63391c3fc85e534b` | feat(installed): surface update status and audit CI history | **green** | 2026-11-12 | [43233834076](https://github.com/SakibShahariar/copr-hub/actions/runs/43233834076) |
| `b9020080e0764ed5856bc154ba07744dc5b442dc` | fix(search): use COPR full-text project search | **green** | 2026-11-12 | [43235018143](https://github.com/SakibShahariar/copr-hub/actions/runs/43235018143) |
| `420c45ce7059905ee780ef7845234e69a35dbf9b` | fix(search): deserialize paginated COPR results | **green** | 2026-11-12 | [43235761345](https://github.com/SakibShahariar/copr-hub/actions/runs/43235761345) |
| `33f9d69f0dfb3f7df341dee59f8814276e5cc05b` | feat(search): rank COPR results by relevance | **red** | 2026-11-12 | [43238490566](https://github.com/SakibShahariar/copr-hub/actions/runs/43238490566) |
| `7025808bc620933d7af3b77647f6e024524284dd` | fix(search): keep fuzzy ranking portable and formatted | **red** | 2026-11-12 | [43238694601](https://github.com/SakibShahariar/copr-hub/actions/runs/43238694601) |
| `4d9bde02883b2722ccb1d9b5695722abae4bfc42` | style(search): apply rustfmt to relevance selector | **red** | 2026-11-12 | [43238811094](https://github.com/SakibShahariar/copr-hub/actions/runs/43238811094) |
| `c8158cbce2cc3d5b2aee546470e1847fad595da6` | fix(search): preserve unknown COPR match ordering | **red** | 2026-11-12 | [43238987455](https://github.com/SakibShahariar/copr-hub/actions/runs/43238987455) |
| `dea90eab197986c187ab1f97b3f03b2576bd4c71` | style(search): format edit distance calculation | **red** | 2026-11-12 | [43239093538](https://github.com/SakibShahariar/copr-hub/actions/runs/43239093538) |
| `eac293aacc18a9af60a298245dcf619e7bfc3674` | test(search): cover short-query fuzzy threshold | **red** | 2026-11-12 | [43239215341](https://github.com/SakibShahariar/copr-hub/actions/runs/43239215341) |
| `3f43212386c5e1d14b80d653fcef149090982221` | test(search): compare equally ranked project names | **green** | 2026-11-12 | [43239361770](https://github.com/SakibShahariar/copr-hub/actions/runs/43239361770) |
| `0f2aff926d2b7e455b97097b2d1b1f99303dc4a2` | docs(search): describe relevance ranking and audit CI | **green** | 2026-11-12 | [43239871757](https://github.com/SakibShahariar/copr-hub/actions/runs/43239871757) |
| `e7500338ca2107aa9ea027b9ace4628d9c3d639a` | fix(search): keep fuzzy matches behind explicit COPR hits | **red** | 2026-11-12 | [43240371763](https://github.com/SakibShahariar/copr-hub/actions/runs/43240371763) |
| `6c62ba5682cbd557b89e1e7af8bd42b3f708d09d` | test(search): assert fuzzy tier without outranking explicit hits | **green** | 2026-11-12 | [43240592812](https://github.com/SakibShahariar/copr-hub/actions/runs/43240592812) |
| `dfcab23347a9b0338ccb9fc05a1cebb7a91d741a` | fix(ui): restore time imports and escape COPR markup | **green** | 2026-11-12 | [43255879522](https://github.com/SakibShahariar/copr-hub/actions/runs/43255879522) |
| `a53ecf247cf99405623383ca3e77486b4e6e41a1` | fix(repositories): show installed COPR package names | **red** | 2026-11-12 | [43258764703](https://github.com/SakibShahariar/copr-hub/actions/runs/43258764703) |
| `0e3df7c2bf431b01d8ca2d5e5159ca12d6bd7b1e` | fix(system): delimit DNF5 package query output | **red** | 2026-11-12 | [43258923528](https://github.com/SakibShahariar/copr-hub/actions/runs/43258923528) |
| `674d5dbe8b13842e653c618b2d2db978e5cc0997` | test(system): assert non-COPR origins are parsed | **green** | 2026-11-12 | [43258995937](https://github.com/SakibShahariar/copr-hub/actions/runs/43258995937) |
| `0fab3a5e1e070e8b9de0dd5397d741754402e956` | fix(ui): constrain repository details popover | **red** | 2026-11-12 | [43260961537](https://github.com/SakibShahariar/copr-hub/actions/runs/43260961537) |
| `1aede0427807d1a5af2843400d8d7ae728c7d433` | fix(ui): restore repository action menu interaction | **green** | 2026-11-12 | [43265148583](https://github.com/SakibShahariar/copr-hub/actions/runs/43265148583) |
| `9e494ccfb22cedb3b29902967ce99a8b3c4fc35` | fix(ui): use menu button popover lifecycle | **green** | 2026-11-12 | [43265577679](https://github.com/SakibShahariar/copr-hub/actions/runs/43265577679) |
| `5ba6ee70407fd7311590fc5750dcd52237fa18ca` | fix(ui): make repository menu keyboard-focusable | **green** | 2026-11-12 | [43267194014](https://github.com/SakibShahariar/copr-hub/actions/runs/43267194014) |
| `6943da45c62e766d2de3e19eac4d93fea5f5276f` | fix(installed): offer safe DNF5 permission repair | **red** | 2026-11-12 | [43271812234](https://github.com/SakibShahariar/copr-hub/actions/runs/43271812234) |
| `92b84bf6ff0489cc0579cca1cdba1a02d8cafb42` | fix(repositories): expose DNF permission repair where needed | **red** | 2026-11-12 | [43272140474](https://github.com/SakibShahariar/copr-hub/actions/runs/43272140474) |

## Red-cross investigation log

- `6943da45c62e766d2de3e19eac4d93fea5f5276f` — **Check formatting** rejected the fixed `chmod` argument list and long permission-candidate assertions in `src/system.rs`. These were corrected in `92b84bf6ff0489cc0579cca1cdba1a02d8cafb42`, but that commit still failed formatting on the metadata-helper signature; the final correction is in the current follow-up. Both runs skipped tests, compilation, and Clippy.

- `f019e083e03cd36f1d9ecbbb346d8de0942dba60` — **Run unit tests** failed because `window.display()` was ambiguous between GTK traits. The accessor was explicitly disambiguated in `8162394345e315668400b9ed91d969dab9c76cc1`; the later saved-page batch passed in `a696c91b8aa8bf2a4f177b2ff9c1f79429e1df3a`.
- `b55d350d7179d89f7a28fd46f39c33f8949b368e`, `8162394345e315668400b9ed91d969dab9c76cc1`, `08ec865137c1d34e552f35a37f06a43899c3cc90`, and `b438e3940e9fc5c7ed3b6ef725c11db67d06582f` — **Check formatting** failed on successive formatting changes in `src/ui/saved_page.rs`. The resulting saved-page batch passed at `a696c91b8aa8bf2a4f177b2ff9c1f79429e1df3a`.
- `e31cf6182ded5bfbbb2b9f7ba98bd5435361828a` — **Run unit tests** failed because the pinned libadwaita Rust bindings do not expose `adw::SwitchRow`. Replaced with `gtk::Switch` inside `adw::ActionRow`; subsequent compatibility work passed at `a696c91b8aa8bf2a4f177b2ff9c1f79429e1df3a`.
- `1eb12fe1eab4a251391f7fb52f629303f61b3f20` — **Run unit tests** failed because `adw::SwitchRow` and `adw::ToolbarView` were unavailable in the pinned bindings. The switch rows and application shell were rewritten with supported widgets in `7c59c47ab4d020e8af898097eae3373f283741d2` and `08ec865137c1d34e552f35a37f06a43899c3cc90`; the final compatible UI batch passed at `a696c91b8aa8bf2a4f177b2ff9c1f79429e1df3a`.
- `7c59c47ab4d020e8af898097eae3373f283741d2` — **Run unit tests** still failed because `adw::ToolbarView` was unavailable. Removed that unsupported shell API in `08ec865137c1d34e552f35a37f06a43899c3cc90`; later green validation at `a696c91b8aa8bf2a4f177b2ff9c1f79429e1df3a`.
- `4eaa0ed930ebbba24d1160fee28ec34a3aedb697` — **Check formatting** failed on the saved-project empty-state description. Formatting was corrected in `e01b77ab5ac4c598bf9635fb94fcf8f3d6dc7675`, whose CI passed.
- `47bcc14867b3ecbc2ee231c7c79912544c0252dd` — **Check formatting** failed on the repository-file label in the new actions popover. Formatting was corrected in `fb2d289687234ed015eaef37166ce8d24828f9c3`, whose CI passed.
- `6786e2b9a50979ca4961ed3b05bfda39bb58656c`, `d5a4cd06376cb10b3a96d352c6bd4401f3033d71`, and `3162168d2c8d02fa33fb57a98162b0ebfeca5326` — **Run unit tests** failed because a helper insertion accidentally removed the `bool` return type from `is_web_url`. Restored the signature in `2a96076780ddc8b4802832c03387daee95482e94`; its CI run passed.
- `33f9d69f0dfb3f7df341dee59f8814276e5cc05b` and `7025808bc620933d7af3b77647f6e024524284dd` — **Check formatting** rejected the multiline relevance dropdown expression. Applied the exact rustfmt layout in `4d9bde02883b2722ccb1d9b5695722abae4bfc42`.
- `4d9bde02883b2722ccb1d9b5695722abae4bfc42` and `c8158cbce2cc3d5b2aee546470e1847fad595da6` — **Check formatting** rejected the edit-distance substitution expression. Applied rustfmt's multiline layout in `dea90eab197986c187ab1f97b3f03b2576bd4c71`.
- `dea90eab197986c187ab1f97b3f03b2576bd4c71` and `eac293aacc18a9af60a298245dcf619e7bfc3674` — **Run unit tests** exposed two flawed test assumptions: different suffix lengths were not equal relevance scores, and the short-query fixture was actually a valid prefix. Corrected the short-query fixture in `eac293aacc18a9af60a298245dcf619e7bfc3674` and used equal-length suffixes in `3f43212386c5e1d14b80d653fcef149090982221`; the final run passed all 104 tests.
- `92b84bf6ff0489cc0579cca1cdba1a02d8cafb42` — **Check formatting** expected the DNF metadata helper signature on one line. Corrected in `001900350150fcc37746701597566511f30cb074`; that commit's CI result is pending/unavailable.
- `001900350150fcc37746701597566511f30cb074` — **Check compilation** failed: the package-removal callback in `src/ui/installed_page.rs` omitted the newly required fourth `repair_permissions` argument. Fixed in the current follow-up by threading the button through the installed-row renderer and refresh callback.
- `0fab3a5e1e070e8b9de0dd5397d741754402e956` — **Check formatting** failed because rustfmt expected the repository-file label construction on one line. The formatting was corrected in `1aede0427807d1a5af2843400d8d7ae728c7d433`; CI completed green at run `43265148583`. The later menu-lifecycle and keyboard-focus commits also completed green CI at runs `43265577679` and `43267194014`, although live GNOME activation remains unverified.
- `a53ecf247cf99405623383ca3e77486b4e6e41a1` and `0e3df7c2bf431b01d8ca2d5e5159ca12d6bd7b1e` — **Run unit tests** failed because a new parser test incorrectly expected non-COPR repository origins to be discarded. The parser intentionally records safe origins for all repositories; the repository UI looks up only the COPR ID it is displaying. Corrected the test to assert that the Fedora-origin row is parsed in `674d5dbe8b13842e653c618b2d2db978e5cc0997`; its CI passed all 106 tests and all remaining checks.
- `e7500338ca2107aa9ea027b9ace4628d9c3d639a` — **Run unit tests** found one stale test expectation after moving fuzzy matches below explicit description matches. Updated the test to assert the fuzzy tier directly in `6c62ba5682cbd557b89e1e7af8bd42b3f708d09d`; its CI run passed all 104 tests.

All failures in this reviewed range have a subsequent fix and green CI validation. No pending or unavailable checks remain in the range.

## Session history

| Date | Reviewed range / checkpoint | Result summary |
|---|---|---|
| 2026-11-02 | Initial checkpoint: `cf6d142db537f0bf13a2e098015cbbabad90285d` | Latest commit queried; empty status response recorded as unavailable. Earlier history not retroactively audited. |
| 2026-11-12 | `cf6d142db537f0bf13a2e098015cbbabad90285d` → `2a96076780ddc8b4802832c03387daee95482e94` | Reviewed 31 commits: 18 green, 13 red; every red result was diagnosed and followed by a green fix/validation commit. |
| 2026-11-12 | `2a96076780ddc8b4802832c03387daee95482e94` → `420c45ce7059905ee780ef7845234e69a35dbf9b` | Reviewed 3 commits; all 3 had completed green CI runs. |
| 2026-11-12 | `420c45ce7059905ee780ef7845234e69a35dbf9b` → `3f43212386c5e1d14b80d653fcef149090982221` | Reviewed 7 commits: 1 green, 6 red; all six red results were diagnosed and followed by a green fix/validation commit. |
| 2026-11-12 | `3f43212386c5e1d14b80d653fcef149090982221` → `0f2aff926d2b7e455b97097b2d1b1f99303dc4a2` | Reviewed 1 documentation commit; CI completed green. |
| 2026-11-12 | `674d5dbe8b13842e653c618b2d2db978e5cc0997` → `5ba6ee70407fd7311590fc5750dcd52237fa18ca` | Reviewed 4 commits: 1 red and 3 green. The formatting failure was corrected by the next commit and all subsequent menu commits passed CI; live repository-menu activation remains unverified in a GNOME session. |
| 2026-11-12 | `5ba6ee70407fd7311590fc5750dcd52237fa18ca` → `92b84bf6ff0489cc0579cca1cdba1a02d8cafb42` | Reviewed 2 commits; both had formatting failures. The first failure was partially corrected in the second, which still had one rustfmt mismatch; a follow-up correction is pending CI. |
| 2026-11-12 | `6c62ba5682cbd557b89e1e7af8bd42b3f708d09d` → `674d5dbe8b13842e653c618b2d2db978e5cc0997` | Reviewed 4 commits: 2 green, 2 red; both red runs were diagnosed as a flawed new test assertion and followed by a green correction. |
| 2026-11-12 | `0f2aff926d2b7e455b97097b2d1b1f99303dc4a2` → `6c62ba5682cbd557b89e1e7af8bd42b3f708d09d` | Reviewed 2 commits: 1 red, 1 green; the red test expectation was corrected and final CI passed. |


## Follow-up CI review after `92b84bf`

This section records every direct-to-master commit after the previous ledger table checkpoint. Failed runs remain visible; subsequent green runs are recorded separately rather than erasing the failures.

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| `001900350150fcc37746701597566511f30cb074` | style(system): apply rustfmt to DNF repair checks | red (#43272320693) |
| `5edc0d528dd0195462a2a0f25d733cbc171ce31d` | fix(installed): refresh after package removal | green (#43281811968) |
| `f8a44a86d1ce4ce5d77c27869bfba2d57091cf8c` | fix(system): repair all DNF5 state file permissions | red (#43284052569) |
| `c31c9f6b631b87e286036043945bf0c246ebba34` | fix(system): reuse safe state-file repair predicate | red (#43284181983) |
| `7b8d781fc71e8d6e982283f524ea0818801c83dc` | style(system): format DNF5 permission repair | green (#43284328026) |
| `5c1b8d2120d8dcb91cd22f7ba201a3f632e66d25` | fix(ui): show DNF permission repair for state-file errors | red (#43286341476) |
| `cffeecfb7b0686f6d1474a6f7bd4423809af3d62` | fix(system): remove obsolete DNF repair detector | red (#43286597530) |
| `694d3ceb3c399a58a7de9e2e4952bebf0081d2b4` | fix(repositories): open actions in a transient window | red (#43286692375) |
| `11d2009fd4b3d341326ebeaf1df06012c7b4079f` | fix(system): remove unused DNF repair helper | red (#43287307194) |
| `23397aa8251445a0da44b9dfa373f524c0a59944` | test(system): remove obsolete DNF repair test | green (#43290410800) |
| `bfdbf4162eb52466dc6a6a5523204ceb9eb5909b` | build: enable libadwaita 1.5 APIs | red (#43293426900) |
| `bbde160410b8dd847e4eaa22f49e7c74be8a18c0` | fix(ui): use AdwDialog for repository actions | red (#43293434496) |
| `3c37342692819c59468a3f596850022d6da8bb63` | fix(ui): replace deprecated view switcher title | green (#43294420743) |
| `3f915ba1710ca011e062e1c37f846b39c06edff0` | fix(storage): stabilize persisted project identities | red (#43305091795) |
| `96980e912d476d207d3882c68bf2f1c1789abc07` | fix(monitoring): persist legacy key migrations | red (#43305207520) |
| `0bd8d8e07b79eda3c00fa6fb9532ffb393128220` | style(storage): format stable identity helpers | red (#43305351573) |
| `98fa296215df8feccaf6ce69a8f4bb3e3445234e` | fix(storage): satisfy lint for identity migration | green (#43305656097) |
| `889a8cbd0a3e9de068d6d4f6c65965d3f2542786` | test(storage): verify legacy project data migration | red (#43305999862) |
| `2fd9207c59615e502ef0d1777719a161e7e64f59` | fix(snapshots): import cache path type | green (#43306263103) |
| `c76cb08bd1e9e7c696670e3b94fc635a732598b8` | fix(storage): serialize local state updates | red (#43306863585) |
| `c65fbe29ddf73f954ab0b2cfa6aa345b48dec3a3` | style(storage): format serialized state access | red (#43307495721) |
| `2505919e14117b75ec542e1adaa97924ccbb5931` | style(storage): clean serialized access formatting | green (#43307784906) |
| `32ddbe8751c6339259b8fc58957b03b255aea237` | fix(copr): validate project identity before API use | red (#43308349486) |
| `e762dfc9e9cfd503c848ef63f6aca413e7d7d8a7` | style(copr): format validated project actions | red (#43308623871) |
| `ef0b22334b449b058cdb450a0e2519ea8092e8f4` | fix(system): harden DNF command and repair paths | red (#43308762100) |
| `6ab705c407bb7ff7e729ea04b24fba3df45fe881` | fix(copr): preserve canonical project URL path | red (#43308942614) |
| `1a5805201dadeb0316deb6376a4f95f9c8572b0a` | style(system): format DNF safety checks | red (#43309059831) |
| `d7b8126472af4f77e4a766bba32cc7b70d28f1da` | fix(system): apply hard-link guard to repair checks | green (#43309372136) |
| `40d786a9d992ce6f649bef2db710e8ad91ff2bcd` | fix(activity): report imported history truncation | red (#43309715050) |
| `3fb030b5f3f1c17b776badeba996fc1e4a3d0830` | fix(activity): expose history import limit | green (#43309778896) |
| `273754f1b195fca4a88367ababcd6827720b7547` | fix(copr): distinguish active build freshness | green (#43310364215) |
| `62b5253ddf53f9a425845bf4276b009780e2f713` | fix(favorites): validate imported project metadata | red (#43310577379) |
| `0498cafae15417c8fd019a4e353dcb4bc83e29f3` | style(favorites): format homepage validation | green (#43311216725) |
| `17509b440a8a4632cd5646ed4c0454a47dbc8f34` | fix(system): validate and parse repository metadata | red (#43311340332) |
| `21fd0d7b410d9ea1a8e0fe0124a331328f990357` | fix(system): recover poisoned installed-origin cache | red (#43311547523) |
| `74639a3b740456b6b475035f3d2f370b4b3b7665` | style(system): format repository parser and cache recovery | green (#43311697355) |
| `e25878c33490c9e7d81f3a339db51a4a8192f2a8` | fix(monitoring): normalize upstream tag prefixes | green (#43311914968) |
| `2dbf7a493ba90437466f431e38907c224168dc55` | fix(concurrency): prevent overlapping background checks | green (#43312173623) |
| `7b986a96394e7177bdbf3eb9c264c9d4b3102757` | fix(http): respect bounded Retry-After values | green (#43312264923) |
| `d8eaeb73a8808d0523ce5dd7fda09a0a34beb855` | fix(data): sanitize project descriptions and report cache errors | red (#43312483121) |
| `38456f52205b71b1c99d40a68dfeae465bdaf91c` | test(data): exercise real invisible Unicode characters | red (#43312565211) |
| `a49f4bd7fe338f45cced6cf8615f7d73db2c50e6` | fix(upstream): evict release cache entries by recent use | red (#43312774389) |
| `3483814cfacb3e9d5aad89bbfa873f4decb4385c` | style(data): format cache and sanitizer changes | red (#43312911903) |
| `6cd7f67e143dee17579e42645c09123d8518b1ae` | style(upstream): format LRU cache and finalize audit triage | red (#43313080637) |
| `87b6b58d56bbc2d3fd18cb822d1d515f97ab6325` | fix(upstream): align LRU cache entry types | red (#43313147939) |
| `838ab901794a4e2e2abf111dc831f6592426db22` | fix(copr): classify monitoring failures with typed errors | red (#43313223557) |
| `eda369dee2edb53fa1e24e3149bbdb9356b0fc6f` | fix(tests): repair typed errors and cache fixtures | red (#43313494166) |
| `c3b97f00f4c727689d668c89b8ca6e23186d86b0` | test(system): isolate command environment and exercise fake DNF | red (#43313616285) |
| `7b8d876f1a5e4678c2828761d912e54c22179f16` | fix(favorites): borrow sanitized project during validation | red (#43313715966) |
| `5be8ddb69a40ee29a48d45f125f1e00ae34c3a94` | test(system): cover fake DNF RPM and pkexec commands | red (#43313933095) |
| `babdcfa434e91b658f3696db1042f608e7e970cb` | style(system): format fake command test | red (#43314139710) |
| `046fdd59f115f9a0732132a358ccb9e79a386b48` | fix(data): validate favorites and touch cached releases | red (#43314382227) |
| `dae4088e3d250e325c3565908c3edbea769b1653` | fix(favorites): remove needless project borrows | green (#43314601853) |
| `b10324701778c063f5ea1bce984278dd03ce95d3` | fix(activity): move history file operations off GTK thread | red (#43315198540) |

### Failure diagnosis and recovery

- The DNF permission-repair and repository-action sequence had several red runs while obsolete helpers, tests, and libadwaita APIs were being replaced. The focused follow-up commits restored the DNF repair tests and migrated the repository dialog to supported libadwaita APIs; `3c37342` is green.
- The COPR search, package-origin, and monitoring changes had intermediate formatting, compile, and test failures. Follow-up fixes are recorded above; the combined validation run `74639` is green for the repaired package-origin/monitoring changes.
- The Perplexity Category A batch initially exposed formatting, type, test-fixture, and Clippy failures across the sanitizer, persistent cache, typed error, and command-environment work. The follow-ups corrected the Unicode fixtures, LRU cache entry types, test imports/borrows, and rustfmt output. The final Category A head `dae4088` passed formatting, all 133 unit tests, compilation, and Clippy.
- Activity-history I/O offloading is the next Category B change. Its current commit is not included in this historical section yet; record its CI outcome in the next ledger update.

### Checkpoint

- Reviewed through: `dae4088e3d250e325c3565908c3edbea769b1653` (green).
- Current branch at this ledger update: `b10324701778c063f5ea1bce984278dd03ce95d3`.
- Next review: commits after `b10324701778c063f5ea1bce984278dd03ce95d3`, including the pending activity-history I/O change.


## Follow-up review after `b103247`

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| `4665aa5c7b6486da61158efb1b2d35fa93a7233d` | fix(favorites): move project save operations off GTK thread | red (#43315405910) |
| `b9a905e2ef351e84bfdfe574e496d1dfb0eaeb15` | fix(activity): remove duplicate refresh callback tail | red (#43315508834) |
| `bba155e21e7dbe8d513a8e94e58286da370a359c` | style(activity): format asynchronous refresh signature | red (#43315704917) |
| `72e89e8d7f5e858d3b7a202a5a524a67accb4e55` | fix(activity): report structured import summary | red (#43315919045) |
| `f61e49ce618eae22fd1dc1d228481df8b024020b` | fix(activity): clone export filters before background work | green (#43316104818) |

### Activity and favorites follow-up diagnosis

- `b103247` first exposed a duplicated tail from the replaced activity clear callback; `b9a905e` removed it, then rustfmt required the refresh signature to be collapsed in `bba155e`.
- `72e89e8` exposed that `ActivityImportSummary` is structured data, not a displayable integer; `f61e49c` now reports its added/incoming/duplicate/dropped fields and clones chooser filters before moving them to the worker.
- `4665aa5` and its follow-ups moved favorites save/remove plus activity-history import/export/clear/load into background workers. The final follow-up `f61e49c` is green; live GNOME responsiveness and feedback still require user validation.
- The repository-origin guard issue `#60` is being fixed with explicit state instead of user-facing label parsing. This commit's CI result will be recorded in the next ledger update.

### Checkpoint

- Reviewed through: `f61e49ce618eae22fd1dc1d228481df8b024020b` (green).
- Next review: commits after `f61e49ce618eae22fd1dc1d228481df8b024020b`.


## Follow-up review after `f61e49c`

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| `e4de71bcb622ec17cc7515fef3708f625b6d66f6` | fix(repositories): guard actions with explicit origin state | red (#43316460232) |
| `1a69bb4c2d730b80357e068426bec3db69612512` | style(repositories): format origin state test | red (#43316671836) |
| `9b409f6fb18dbef1158ea0b04c1dff4e6f002718` | style(repositories): match origin state test formatting | green (#43317002401) |

### Repository-origin state follow-up

- `e4de71b` introduced the explicit repository-origin state and focused state test; the first run failed only because the assertion formatting did not match rustfmt.
- `1a69bb4` corrected the first formatting diff but rustfmt required the alternate chained-assert layout; `9b409f6` matches rustfmt and passed formatting, tests, compilation, and Clippy.
- Category A is complete again. #60 is closed after green CI. Activity/favorites operations (#61/#62) and chooser re-entry prevention (#59) remain Category B pending live GNOME validation.
- This commit's CI result will be recorded in the next ledger update.

### Checkpoint

- Reviewed through: `9b409f6fb18dbef1158ea0b04c1dff4e6f002718` (green).
- Next review: commits after `9b409f6fb18dbef1158ea0b04c1dff4e6f002718`.


## Follow-up review after `9b409f6`

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| `081fbc2de2f4587012aa72bfb8421e482d8caf19` | fix(activity): prevent repeated chooser launches | green (#43317277814) |

### Chooser re-entry follow-up

- `081fbc2` passed formatting, unit tests, compilation, and Clippy. It keeps Activity Import/Export disabled from chooser launch through cancellation or background-worker completion.
- Saved-project Import is being updated to use the same lifecycle: disable at chooser launch, remain disabled through preview and confirmation, and restore on cancel, preview failure, or import completion. This commit's CI result will be recorded in the next ledger update.

### Checkpoint

- Reviewed through: `081fbc2de2f4587012aa72bfb8421e482d8caf19` (green).
- Next review: commits after `081fbc2de2f4587012aa72bfb8421e482d8caf19`.


## Follow-up review after `081fbc2`

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| `434b34f65b6ccfbb6153e33b302cc2a99c30d8fc` | fix(favorites): prevent repeated import dialogs | green (#43317501194) |

### Repository duplicate-action protection

- `434b34f` passed formatting, unit tests, compilation, and Clippy. Saved-project Import stays disabled from chooser launch through preview, confirmation, cancellation, and import completion.
- This commit adds per-row button state to repository Enable/Disable/Remove flows. It keeps the initiating action disabled during COPR compatibility lookup and confirmation, restores it on cancellation or operation failure, and relies on repository refresh to replace it after success. CI outcome will be recorded in the next ledger update.

### Checkpoint

- Reviewed through: `434b34f65b6ccfbb6153e33b302cc2a99c30d8fc` (green).
- Next review: commits after `434b34f65b6ccfbb6153e33b302cc2a99c30d8fc`.


## Follow-up review after `434b34f`

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| `86c6d6c4b6acdec32b83de7451814160b2a21ca9` | fix(repositories): prevent duplicate repository actions | green (#43318053837) |

### Repository action follow-up

- `86c6d6c` passed formatting, unit tests, compilation, and Clippy. Repository Enable/Disable/Remove actions now disable the originating button through compatibility lookup, confirmation, and privileged DNF work, restoring it on cancellation or failure.
- The next package-action change extends the same lifecycle to Installed-page Remove and Project Details Install. Its CI result will be recorded in the next ledger update.

### Checkpoint

- Reviewed through: `86c6d6c4b6acdec32b83de7451814160b2a21ca9` (green).
- Next review: commits after `86c6d6c4b6acdec32b83de7451814160b2a21ca9`.


## Follow-up review after `86c6d6c`

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| `bcc213e3158a06f257cdb220c7fbd4dae9ac335a` | fix(packages): prevent duplicate package operations | green (#43318379172) |

### Package and dependency action follow-up

- `bcc213e` passed formatting, unit tests, compilation, and Clippy. Installed-page Remove and Project Details Install buttons are disabled through confirmation and DNF completion, then restored on cancellation/failure or refreshed on success.
- This commit prevents duplicate dependency windows by disabling the originating Dependencies button until its modal window closes. CI outcome will be recorded in the next ledger update.

### Checkpoint

- Reviewed through: `bcc213e3158a06f257cdb220c7fbd4dae9ac335a` (green).
- Next review: commits after `bcc213e3158a06f257cdb220c7fbd4dae9ac335a`.

## Follow-up review after bcc213e

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 4ec170f32ca0bbc334d926682ba0ae74236550f6 | fix(packages): prevent duplicate dependency windows | green (#43318570535) |
| 1e32e174c7e8c94fe66c97ba2f2b51f388aa82b6 | fix(storage): preserve damaged user data for recovery | red (#43362403596) |
| f70d87cebc190ffb979465f6a59812b5a6f5637a | fix(favorites): preserve corrupted saved-project data | red (#43362429792) |
| 259acbb6bd2729ddfcda9ac885b7c39a24466ad8 | fix(activity): preserve corrupted history for recovery | red (#43362450488) |
| be390b3ae0583b800f799b0b443defa507a7d65b | fix(saved): offer recovery for damaged project data | red (#43362491757) |
| 2eb1edfccfa07a0a2b69298111d33a9982df23f0 | fix(activity): offer recovery for damaged history | red (#43362510560) |
| 93983b0d208b8622a59ca561edbebbdebf6e302d | fix(activity): keep recovery action at module scope | red (#43362534199) |
| 963d3c3b11b7402f9852303d195f66f9112bd04a | test(data): keep preserved corruption backups intact | red (#43362557972) |
| 7adfb19cbe8aab1d2fea865aa422de7df45935a4 | test(data): keep preserved corruption backups intact | red (#43362562620) |
| 0d87c9a4e01a13cc88f660c33c1d535c679e6ace | style(storage): format corruption preservation helper | red (#43362621079) |
| 313d2fbd79484e0a0e275a7037604f31036ae8f5 | style(favorites): format recovery test timestamps | red (#43362632740) |
| c91993692d192d9b9c830a502ae34b09b30fdee2 | style(activity): format recovery validation and tests | red (#43362771934) |
| 892a8b88d2792d084383571e7333a30ee3980f87 | style(activity): format recovery action boundaries | red (#43362785860) |
| 2e4b6cb3841c56099dd6358368db7b9972a0c076 | style(activity): format recovery test timestamps | red (#43362931195) |
| c7b966987341a11ef1b1a4a73754d837c29be595 | style(favorites): format recovery test timestamps | green (#43362937433) |

### Damaged local-data recovery follow-up

- The intermediate red runs above failed only at cargo fmt --all -- --check; their formatting differences were corrected in subsequent commits. No test, compilation, or Clippy failure remained on the final recovery commit.
- #141 and #146 now preserve invalid favorites/activity files under timestamped sibling .corrupt-* names only after explicit user confirmation. The original bytes are retained; the app then starts with an empty list/history. Valid files are refused by the recovery path.
- Final validation at c7b9669 passed formatting, all 139 unit tests, cargo check --all-targets, and Clippy. Live GNOME recovery and manual-restore validation remains outstanding.

### Checkpoint

- Reviewed through: c7b966987341a11ef1b1a4a73754d837c29be595 (green).
- Next review: commits after c7b966987341a11ef1b1a4a73754d837c29be595.

## Follow-up review after c7b9669

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 4b3d267bdb3991917a6f5fe132879e847bfbffc0 | fix(monitoring): improve manual scan and backup feedback | red (#43363293716) |

- The 4b3d267 run failed only at cargo fmt --all -- --check. The reported rustfmt differences are corrected in the follow-up formatting commit; tests, compilation, and Clippy had not run on this failed attempt.
- The monitoring progress indicator, human-readable worker failure, and actionable scheduled-backup error guidance are implemented; final CI verification is pending.

## Follow-up review after d77d2ab

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| d77d2abc592d63a4e3e9bed366f5d39cd5657349 | style(monitoring): format progress and backup guidance | green (#43363490031) |

- The progress indicator and backup-guidance changes passed formatting, all 140 unit tests, cargo check --all-targets, and Clippy.
- #66–#68 are implemented; live GNOME animation, error feedback, and notification delivery remain to be verified.
- The next review starts after d77d2abc592d63a4e3e9bed366f5d39cd5657349.
 
## Follow-up review after d77d2ab

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| fd06ca0e8cc42fc1a738b8568890f41f8017c105 | fix(discover): separate activity persistence warnings | green (#43363655724) |

- The Discover feedback change passed formatting, all 140 unit tests, cargo check --all-targets, and Clippy.
- #70 now keeps search-result feedback independent from activity-history persistence errors; the separate warning and detailed stderr diagnostic remain to be checked in a live GNOME session.

### Checkpoint

- Reviewed through: fd06ca0e8cc42fc1a738b8568890f41f8017c105 (green).
- Next review: commits after fd06ca0e8cc42fc1a738b8568890f41f8017c105.
 
## Follow-up review after fd06ca0

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| a6bd4107930e14aaae451151697fdabe7409c608 | fix(project-details): refresh content in place | red (#43363943203) |

- The a6bd410 run passed formatting, all 140 unit tests, and cargo check --all-targets. Clippy failed on one needless double borrow in the new in-place refresh helper; that borrow is removed in the follow-up.
 
## Follow-up review after fd06ca0

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| a6bd4107930e14aaae451151697fdabe7409c608 | fix(project-details): refresh content in place | red (#43363943203) |
| 0b7617839fbac2e5842b2512a943a7dca9982d60 | fix(project-details): remove redundant window borrow | green (#43364104258) |

- The first in-place refresh attempt passed formatting, all 140 tests, and compilation but Clippy found one needless double borrow. The follow-up removed it and passed all CI checks, including Clippy.
- #72 now refreshes the existing details window and restores the prior scroll position. Live GNOME validation remains pending.
 
## Follow-up review after 0b76178

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 81904756ffa30adc3a2951cb27998020afaf6994 | feat(discover): paginate COPR search results | red (#43364383819) |

- The 8190475 run failed only at cargo fmt --all -- --check. The reported line-wrapping differences are corrected in the follow-up formatting commit; tests, compilation, and Clippy were skipped.
 
## Follow-up review after 0b76178

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| ff4f3ac957390ae09451aa230e2b3206c51eed5a | style(discover): format paginated search requests | red (#43364552967) |

- The ff4f3ac run passed formatting, all 142 unit tests, and cargo check --all-targets. Clippy found only the now-unused legacy search_projects wrapper; the UI and tests use search_projects_page directly, so the wrapper is removed and its empty-query test now covers the paginated API.
 
## Follow-up review after 0b76178

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| a45dfcca4a7b73201124141ed985fd2212f59757 | fix(discover): remove unused search wrapper | green (#43364761455) |

- The a45dfcc follow-up passed formatting, all 142 unit tests, cargo check --all-targets, and Clippy. The pagination implementation is now compiled and lint-clean; live COPR search behavior remains to be verified.
 
## Follow-up review after a45dfcc

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 1264f16dab1d76867caae8cc962914da7ce59365 | fix(discover): deduplicate paginated project results | red (#43364911453) |

- The 1264f16 run failed only at cargo fmt --all -- --check because rustfmt wanted the helper signature on one line. Formatting is corrected in the follow-up; tests, compilation, and Clippy were skipped.
 
## Follow-up review after 1b7af70

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 1b7af707099c58ef3aca1f2493500e650788d8ee | style(discover): format project deduplication helper | green (#43365049415) |

- The pagination/deduplication follow-up passed formatting, all 143 unit tests, cargo check --all-targets, and Clippy.
- #91 now has offset pagination, a Load more control, retry-safe error handling, stable local sorting/filtering, and duplicate suppression across pages. Live COPR search validation remains pending.
 
## Follow-up review after 1b7af70

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| c248cf2dce0d0b36d8011e75b5634a5f96c89f09 | fix(ui): clarify package and build target summaries | red (#43365495750) |

- The c248cf2 run failed only at cargo fmt --all -- --check. Rustfmt requested line wrapping in bounded_lines and the repository-origin UI; those changes are corrected in the follow-up. Tests, compilation, and Clippy were skipped.
- Corrected the prior pagination ledger entry: run 43365049415 passed 143 tests, not 144.
 
## Follow-up review after ce487ce

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| ba9a2c9b0a2a7d00fbb3b85dcdc05a9f2b42a25d | fix(system): bound external command execution | red (#43365845693) |
| ca21e861caef5670a7f0b070595ff67d903fc0d0 | test(system): cover command timeouts | red (#43365866794) |

- Both command-timeout commits failed only at cargo fmt --all -- --check. Their formatting differences are corrected in this follow-up; no tests or compilation ran on those attempts.
- The bounded-command work is preserved unchanged apart from rustfmt formatting.
 
## Follow-up review after ca21e86

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| aa5ebf2b41e7ce5b4d214dc9542f55b2be1cda71 | fix(repositories): report unreadable configuration files | red (#43366114771) |

- The aa5ebf2 run passed formatting but failed compilation because the new recovery test lacked SystemTime/UNIX_EPOCH imports. It also exposed two missing mutable bindings in the concurrent command-timeout reader after its output cap was removed. Both are corrected in this follow-up.


## Follow-up review after 15a66db

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 15a66db56dcde0ace6743e4f91a1f55534c09b3a | fix(system): correct timed command readers and recovery test | red (#43366267733) |

- Formatting, unit tests, and compilation passed. Clippy rejected test-only `SystemTime`/`UNIX_EPOCH` imports at module scope; they are now scoped to the test module.
- Review also found that a child can exit while a descendant keeps inherited stdout/stderr pipes open. Reader completion is now covered by the same deadline, with a regression test for this case.

## Follow-up review after 18b0824

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 18b0824bf914315155e96250a8eb56fe62b7336d | chore: make install-local.sh executable | red (#45444914571) |

- Formatting, installer-script checks, shell lint, desktop metadata validation, and 148/149 unit tests passed. `system::tests::system_command_runs_fake_dnf_rpm_and_pkexec_with_safe_environment` failed when `Command::output()` returned `ExecutableFileBusy` (ETXTBSY) for a freshly written fake script.
- Classification: flaky test setup unrelated to the mode-only change. The fake executables lived in a PID-only temp directory and were exec'd immediately after being written in place, so a stale or still-open inode from another run could block exec.
- Fix in this commit: give the temp directory a per-invocation nanosecond suffix and install each fake script by `fs::rename` from a staged file, so exec always sees a fresh inode. Verified locally with formatting, Clippy, `cargo check --all-targets`, 149/149 tests, and 40 repeated runs of the affected test.

## Follow-up review after 18b0824 (catch-up through 0df9cf4)

CI results below were queried per commit on 2026-12-06. Red entries were each followed by a green follow-up commit; the two unavailable entries had no CI run returned by the query and are recorded as unavailable, not as passes.

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| `14ef4ea940b31420437f2d99aad10ceb328dca10` | test(system): avoid ETXTBSY in fake command test | green (#45445751358) |
| `7a52d05235aa33b29dda0c7c096fd7caaca24418` | feat(ui): use AdwAlertDialog and refresh app icon | red (#45452414900) |
| `933d6cbe584a36a83a44a39a1613d32bd3897d29` | fix(ui): use AdwDialog for all modal secondary views | green (#46416426875) |
| `adc0d3db8c5e2e032c092011fe18e169ea8f73a8` | style(ui): modernize Discover page and application toolbar | green (#46420038051) |
| `12023f55e26d01a33855108e94334c7e63513c62` | fix(discover): keep result rows compact | green (#46422841333) |
| `b2424e54c9801feec3abe86d5c23f264ea89ff71` | style(ui): modernize all remaining pages | green (#46426602263) |
| `26acf08b9e44950b34b9848dfb841eb17d375bb2` | fix(ui): label the overflow menu actions | green (#46427836565) |
| `9d7b97298dced35482e31b5b09a53f1d0a8ff20f` | fix(saved): give the saved-project list a proper empty state | green (#46429695008) |
| `4a507793cb3116f178fe8f07f59622464cc842e5` | fix(saved): give the project list a real minimum height | green (#46431045405) |
| `b24f6ccb2679847ddda323c59015bc8868a11b93` | feat(ui): open project details as an in-app page | green (#46435061615) |
| `eb1de1331cb6fd43a52a79cc52911dc67ed2bfd6` | feat(installed): open package details when a row is activated | green (#46437522287) |
| `6f14e488983d8f076598d4a1bc911640f51d577e` | feat(repositories): open repository details when a row is activated | green (#46442642995) |
| `52a5a2ed34bfb1899bf6dd25722c11a9a65b0dd0` | style(repositories): modernize the manage dialog | green (#46444027657) |
| `7b79cf488fc67d63c541711e13f7015a8f588ad9` | refactor(repositories): move manage actions onto the details page | green (#46445233632) |
| `f75e1e9d370d0fa00fad660063c604d11da3e613` | perf(ui): move activity writes off the GTK thread | green (#46575347391) |
| `5cfe465eca122d0a9509afae16226a18c75dc282` | perf(saved): load favorites off-thread and debounce threshold writes | green (#46576002950) |
| `95df7347a0e7d9ed0f12a57f4c212b066e915b33` | perf(http): reuse blocking clients across requests | green (#46576146543) |
| `9e089e89ad72e06bf9ef5e0994216dc9f2448547` | perf(ui): cache filter state for large lists | red (#46576620389) |
| `8beaec2c83c15b9ca5426911094802b03355780c` | style(activity): move filter test module to end of file | green (#46576738293) |
| `b7386ad2671d82ce1ca05a43da4e269db0a0c35d` | perf(ui): avoid full char vectors when formatting descriptions | red (#46576911958) |
| `adafb654ef0eba6bee696fa326207d9b9c19601c` | style(copr): satisfy clippy iterator lint in description formatter | green (#46577238922) |
| `f23ba2580a8edf42610ffc14dcb768313dd9e230` | perf(saved): run export and import preview off the GTK thread | green (#46804961662) |
| `f767f229025ff987345a27dffda85327dbe5d8ca` | perf(favorites): cache saved-project identities | red (#46805468241) |
| `bc7c68b4c39a9aaec0f2549faafee41ae5b7cfbf` | perf(ui): defer startup cleanup until after the window appears | green (#46805765207) |
| `81b59811d8d505d5510eac863c260291c3dab285` | perf(repositories): prime DNF origin cache in one task | green (#46806031463) |
| `cf84aa68da0291495fbabe69680699ae9821468b` | perf(details): load project snapshots once per page | green (#46806514433) |
| `46dfa60d7aba97688b0bb0858d5f21fbe8886a71` | perf(system): cache the parsed Fedora release | unavailable (—) |
| `ef7ff845f36abe8851fa297d22b914c7cc1a0597` | perf(monitoring): check saved projects with bounded concurrency | green (#46806951812) |
| `2db15ff0a7cbdd3690782cf5652ae7babb021ae0` | perf(discover): cap and append search results incrementally | green (#46809230542) |
| `941eb15504096a619b8764b66974db0891cb938f` | perf(details): skip redundant monitor and matrix rebuilds | green (#46810089108) |
| `0cecb58a531a273d27d01fbae724922982deb6b4` | fix(ui): restore behaviors affected by recent refactors | unavailable (—) |
| `8011cd36f940ea6cfac3d02cc4d230f4fbc1482c` | docs: align feature guide with current behavior | green (#46819833313) |
| `549d629f904c683bf04a15342a0a4e099022ceaf` | fix(favorites): remove only the targeted saved-project entry | green (#46940042656) |
| `f5815eb410affd2f312d0b5389a1502eaf3c2a87` | fix(favorites): unify import limits with the saved-list limits | green (#46941005067) |
| `d7ea5bed7b85a4a5ee11f7954b43c0603c5ca58c` | fix(storage): distinguish atomic-write failures by cause | red (#46942327807) |
| `2c8b4ef266f0014dc003071479d0bf4c3a809173` | fix(storage): fix Clippy io_other_error in write-guidance test | green (#46946656064) |
| `825b91807ac36f753d469e6098db281b5db6792d` | fix(ui): keep backup failure summaries aligned with storage guidance | green (#46947700904) |
| `ff7289c99933f35c714a0b269c91cd29296a089e` | fix(favorites): keep internal errors out of user-facing messages | green (#47284819127) |
| `6f7e3ba9ada57527be10bc9c4e4ce8979eb84a51` | fix(favorites): import the validated preview snapshot | green (#47285385417) |
| `cb8d66d4349ac470f0406f43f365e1fd72ac3f48` | fix(favorites): confirm overwrite before replacing an export | green (#47286115963) |
| `437e543538e7c688977782cc4b484c9d059e5b50` | perf(monitoring): use one no-retry request per project | green (#47291664145) |
| `1f1b192af3e3e7fb4240bb1b5a2e3e856e349647` | feat(monitoring): apply owner alert and baseline decisions | green (#47477523944) |
| `afc65b64643129774585570026ecf4417a3fc590` | fix(monitoring): preserve and report corrupt settings and state | green (#47478930010) |
| `f30d5fa1aa98272e835b1c82d6670b84025ce091` | feat(discover): add Newest first search ordering | green (#47480520475) |
| `fc376bee3b68abb25782a7ece51ebe77d46c7244` | feat(system): allow cancelling privileged operations | green (#47481174900) |
| `5d47915e7e4b40835954bc4686701f8d3a497124` | feat(details): show COPR package download totals | green (#47482213992) |
| `ec8be230f13278e2d20a595ff5cadca202f9bc3c` | feat(compare): include reported downloads in project comparison | green (#47483237294) |
| `f41beb2b1d008c0ecd38841929d83fc6e796a0f7` | feat(discover): rank up to 100 results by reported downloads | green (#47604649538) |
| `e5b99ffdf2270af6580c7a87a9775f417d841d04` | feat(ui): show actual app icons when available locally or remotely | green (#47606714718) |
| `d294abf02e1e8dc4a725116690ca97c918cb98fa` | fix(ui): guard refresh actions and clarify compatibility | green (#47610311716) |
| `8b2491ade8b51af8939f57baa79a8c921d0dbde5` | fix(errors): hide raw command output and improve failure recovery | green (#47612342602) |
| `476f71358591fa6887e28136c8673e937a26fa97` | refactor(ui): split project-details logic and saved comparison | green (#47612680154) |
| `a95e02deb73d96859063e92d3c89ef6a9403b569` | style(activity): remove duplicate refresh-button clones | green (#47612729838) |
| `0df9cf453bf4b9833e1874b342de4633035e4ee7` | fix(ui): escape markup in dynamic row titles and subtitles | green (#47620906840) |

## Follow-up review after 0df9cf4

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| a838d90 | fix(ui): restore project-details scroll position after refresh | green (#47624536973) |
| fef8055 | feat(monitoring): surface state-load failures on the Saved page | red (#47624794004) |
| 209ad2f | fix(monitoring): keep state notice behind a notice-only accessor | green (#47624832769) |

- The fef8055 run failed compilation because the new `load_state_with_notice` exposed the private `PersistedMonitoringState` type in a public return type. Fixed in 209ad2f by returning only the notice text from `state_load_notice()`; verified locally with formatting, 177 tests, and Clippy.


## Catch-up review after 209ad2f (2026-12-06)

The 23 commits after the previous checkpoint through e3425fb were checked against their individual CI runs. Intermediate red runs are retained below; their causes and the subsequent corrective commits are recorded after the table.

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 53541096 | ci: add CodeQL code scanning for Rust and Actions | green (#47626807887) |
| 52a8af44 | fix(ci): use none build mode for CodeQL Rust analysis | green (#47627680228) |
| 854a2f02 | fix(upstream): include host in release cache key and document version formats | green (#47633351304) |
| 47ebc89c | refactor(builds): centralize COPR build-state classification | red (#47633482811) |
| 25f8278d | style(builds): drop needless borrows in build-state checks | green (#47633545872) |
| 5ea073f8 | feat(monitoring): add per-type notification preferences | red (#47634756753) |
| e9bf31a6 | style(monitoring): use struct update syntax in notification preference test | green (#47634814958) |
| bc035a97 | docs: add how-it-works workflow and activity history overview | green (#47636065135) |
| d9f5e7f5 | refactor(ui): split repository details and actions into a submodule | green (#47647134182) |
| 0d54f843 | fix: harden network, cache, backup, and command edge cases | red (#47652697751) |
| f90e8318 | style: format audit fixes and surface backup recovery notices | red (#47652965391) |
| 5020a4ad | style: apply rustfmt to audit fixes | red (#47653031752) |
| 8b83c1a3 | fix: keep pinned icon requests independent of proxy settings | red (#47653093212) |
| b2fc30c2 | fix: iterate repository directory entries correctly | red (#47653264618) |
| 6652498f | fix(monitoring): surface state persistence failures | red (#47653339994) |
| 52d31962 | refactor(ui): extract project monitor rendering module | red (#47653386865) |
| 11467644 | fix: resolve clippy warnings from audit changes | red (#47653465136) |
| db3004d6 | style: format project monitor module imports | red (#47653521543) |
| fae3b739 | fix(backups): avoid blocking settings reads during backup jobs | red (#47653594047) |
| b5fe07b3 | fix(ui): expose package operation helper to UI modules | green (#47653691455) |
| cf73a3a4 | test: cover repository scan diagnostics and tighten icon candidates | red (#47653914338) |
| 0f79322d | fix(monitoring): notify when scheduled state saves fail | red (#47653971271) |
| b701bd80 | style: format repository scan regression tests | green (#47654080432) |
| e3425fbe | refactor(saved): extract saved-project list rendering module | green (#47654204000) |

### Red-run diagnosis and follow-up

- 47ebc89c and 5ea073f8 failed Clippy; 25f8278d and e9bf31a6 respectively corrected the warnings and passed CI.
- 0d54f843, f90e8318, and 5020a4ad failed formatting. The formatting follow-ups were incomplete until the later rustfmt correction commits.
- 8b83c1a3 exposed a repository-scan iterator shadowing bug in unit tests. b2fc30c2 corrected the iterator names; the later Clippy run still caught unused mutability and dead helpers, removed in 11467644.
- 52d31962 and 11467644 failed formatting around the extracted module imports; db3004d6 corrected the import ordering but exposed a visibility error for the re-exported package-operation helper. fae3b739 retained that error while adjusting backup locking; b5fe07b3 widened the helper's internal visibility and passed CI.
- cf73a3a4 and 0f79322d failed only the formatting check due to an extra blank line before the new repository-diagnostic tests. b701bd80 corrected it and passed the full CI workflow.
- e3425fbe passed the full CI workflow after extracting saved-project list rendering. CodeQL for e3425fbe was still running when this ledger was updated; run #47654203936 is pending and is not recorded as green.


## Follow-up commits after e3425fb

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 999a29a5 | docs: reconcile audit triage and CI ledger | green (#47654430403) |
| a44e1bb7 | docs: correct CI ledger catch-up count | green (#47654466572) |
| 6d14943b | fix(backups): retain corrupt-config warning across early reads | red (#47654533232) |
| 573f3f49 | fix(discover): explain unavailable download counts in ranking | red (#47654637693) |
| 4070c76a | style: format backup notice lock access | red (#47654694961) |
| 7c9ba578 | fix(repositories): deduplicate and clarify scan diagnostics | red (#47654777570) |
| 6249addb | fix(backups): specify config-save result error type | green (#47654824747) |
| e91ed0ac | fix(backups): rediscover preserved settings after restart | red (#47654914743) |
| d9eda4cf | fix(backups): preserve settings that cannot be read | red (#47654959202) |
| bd46dc26 | style: format backup config notice regression test | green (#47655022994) |

### Red-run diagnosis and follow-up

- 6d14943b and 573f3f49 failed formatting because rustfmt wanted the backup-notice lock expression on one line. 4070c76a applied that formatting, but its CI run then exposed an ambiguous Result error type in the backup timestamp update closure.
- 7c9ba578 inherited the same E0282 compile error because it was committed before the correction. 6249addb added the explicit Result<(), String> type and passed the full CI workflow.
- e91ed0ac and d9eda4cf failed formatting because of an extra blank line before the backup-config persistence test module. bd46dc26 corrected it and passed formatting, tests, compilation, and Clippy.
- CodeQL for bd46dc26 was still running at ledger update time (#47655023088); it remains pending, not green.


## Continued UI reliability audit after 025182b (2026-12-06)

The following commits were reviewed individually against their CI runs.

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| b81fb148 | fix(repositories): dim actions while origin data is unavailable | red (#47656394649) |
| 03046896 | fix(repositories): keep unavailable actions dimmed | green (#47656416660) |
| a1cb06fd | fix(ui): keep internal error details out of status labels | red (#47658296082) |
| 7f45163d | fix(ui): sanitize remaining settings and comparison errors | red (#47658406492) |
| 576c3d46 | fix(ui): log sanitized project and import failures | red (#47658545814) |
| 0917c545 | style: apply rustfmt to sanitized UI errors | red (#47658761676) |
| 561efb99 | fix(ui): sanitize cached project refresh warnings | red (#47658862698) |
| 85c0c785 | style: fix remaining rustfmt differences in UI errors | red (#47658977877) |
| a62ae7e2 | style: match rustfmt for cached history warning | red (#47659087453) |
| 4adc2817 | test(ui): verify internal errors are hidden from labels | red (#47659293297) |
| 80fdce96 | fix(ui): satisfy clippy for search error reporting | red (#47659364785) |
| bdd800dc | test(ui): import sanitized error helper in regression test | red (#47659417538) |
| 3d3ba852 | style: format sanitized error helper test imports | green (#47659559706) |
| 64130845 | refactor(ui): make sanitized error helper borrow diagnostics | green (#47659678231) |
| c69bc346 | fix(ui): sanitize repository scan failure details | green (#47659774104) |

### Red-run diagnosis and follow-up

- b81fb148 failed unit tests; 03046896 corrected the repository action-state behavior and passed CI.
- a1cb06fd through 85c0c785 initially failed formatting as the error-presenter call sites were normalized across the affected pages. The rustfmt corrections were completed by 3d3ba852.
- a62ae7e2 failed Clippy on a needless borrow in Discover; 80fdce96 corrected the call, and the follow-up test/import commits completed the regression test.
- 4adc2817 failed unit tests because the new test had not imported the helper; bdd800dc added the import, and 3d3ba852 corrected its rustfmt order.
- 64130845 passed formatting, tests, compilation, and Clippy. c69bc346 also passed the full CI workflow after sanitizing repository-scan failures.
- CodeQL for 3d3ba852 (#47659559794), 64130845 (#47659678256), and c69bc346 (#47659774132) all passed.


## Stale-upstream monitoring follow-up after c69bc34 (2026-12-06)

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 951b775b | fix(monitoring): expose stale upstream comparison state | red (#47660381445) |
| 716a490e | fix(monitoring): initialize upstream lookup status in test fixtures | red (#47660516180) |
| fa1e9efe | style: format upstream lookup failure test setup | red (#47660628870) |
| 1968025d | style: format upstream lookup failure test setup | green (#47660738050) |
| b1d02567 | docs: record upstream monitoring reliability fix | green (#47660977087) |

### Red-run diagnosis and follow-up

- 951b775b failed formatting on the new state assignment and two regression-test setup expressions.
- 716a490e retained one remaining rustfmt difference in the failed-lookup test setup.
- fa1e9efe corrected the final formatting difference and passed formatting, all unit tests, compilation, and Clippy.
- CodeQL for 1968025d passed (#47660737904). CodeQL for the follow-up documentation commit b1d02567 also passed (#47660977089).


## Saved-page module extraction after b1d02567 (2026-12-06)

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 406b7cf8 | docs: update DNF recovery triage and CI results | green (#47661475462) |
| 3b151eb1 | refactor(saved): split settings and import-export helpers | red (#47661606653) |
| 5074bcf9 | refactor(saved): move backup import flow into transfer module | red (#47661711764) |
| 0cb51d29 | style: format saved settings and transfer module boundaries | red (#47661813518) |
| 9e27d99b | style: correct indentation in extracted import flow | red (#47661891887) |
| fba0fff2 | fix(saved): match import flow generation state type | red (#47662034971) |
| 9c285f75 | refactor(saved): group import page dependencies | green (#47662181952) |

### Red-run diagnosis and follow-up

- 3b151eb1 and 5074bcf9 failed formatting due to extra blank lines at the ends of extracted modules and incorrect indentation in the moved import callback.
- 0cb51d29 corrected the blank-line layout; 9e27d99b corrected the import callback indentation.
- 9e27d99b then failed unit-test compilation because the extracted context used `Cell<u64>` while the existing refresh generation is `RefCell<u64>`. fba0fff2 corrected the type.
- fba0fff2 passed formatting and unit tests but failed Clippy for too many function arguments and one needless borrow. 9c285f75 grouped the import dependencies into `ImportPageContext` and removed the redundant borrow; the full CI workflow passed.
- CodeQL for 406b7cf8, 3b151eb1, 5074bcf9, and 0cb51d29 passed (#47661475593, #47661606655, #47661711959, #47661813521). CodeQL for 9e27d99b (#47661891941), fba0fff2 (#47662034893), and 9c285f75 (#47662181857) was still running at ledger update time and remains pending.


## Project Details module extraction after 9c285f75 (2026-12-07)

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 20cd948f | refactor(project-details): extract project header and actions | red (#47683474309) |
| 266d0465 | style(project-details): normalize extracted header formatting | green (#47683510373) |
| 28638ca7 | refactor(project-details): extract package and build sections | red (#47683578453) |
| 2b836dbd | style(project-details): normalize extracted section formatting | green (#47683641232) |
| bf308e02 | refactor(project-details): move build history loading into module | red (#47683774554) |
| 0354d2df | style(project-details): format history loader module | red (#47683800553) |
| 5ee9df52 | style(project-details): fix module order and loader spacing | red (#47683887931) |
| f17e5be4 | fix(project-details): avoid redundant history widget borrows | green (#47684034660) |
| 6c9c1a9e | refactor(project-details): isolate monitor and upstream refresh flows | red (#47684117752) |
| 4276b67c | fix(project-details): wire refresh contexts to their owned state | red (#47684180328) |
| c4d3268a | fix(project-details): use refresh context project snapshot | red (#47684216389) |
| ecd1a977 | fix(project-details): correct monitor refresh context type | red (#47684353741) |
| db5bb7d4 | style(project-details): remove trailing page-builder blank line | red (#47684460585) |
| 7a5516f5 | fix(project-details): expose refresh context fields to page builder | green (#47684576659) |

### Red-run diagnosis and follow-up

- 20cd948f and 28638ca7 failed rustfmt because extracted modules retained whitespace-only blank lines; 266d0465 and 2b836dbd normalized the header and section files.
- bf308e02 and 0354d2df failed rustfmt on the loading module's trailing whitespace and module declaration order; 5ee9df52 corrected those. 5ee9df52 then failed Clippy for two needless borrows in the cached-history rendering path; f17e5be4 removed them and passed full CI.
- 6c9c1a9e failed parsing because the extracted refresh function retained an extra closing delimiter. 4276b67c corrected the delimiter but still had an extra generic closing angle bracket in the context type; c4d3268a corrected the snapshot reference but the type typo remained. ecd1a977 corrected the type, after which rustfmt identified one trailing blank line in the page builder; db5bb7d4 removed it.
- db5bb7d4 passed formatting but unit-test compilation exposed private context fields being constructed by the parent page module. 7a5516f5 made the context fields visible to the parent module; formatting, unit tests, compilation, and Clippy all passed.
- CodeQL passed for commits 20cd948f through db5bb7d4 (#47683474276, #47683510442, #47683578391, #47683641219, #47683774516, #47683800505, #47683888005, #47684034588, #47684117819, #47684180273, #47684216297, #47684353732, #47684460628). CodeQL for 7a5516f5 (#47684576623) was still running at ledger update time and remains pending.

### Refactor result

- `src/ui/project_details.rs`: 945 → 250 lines. Project header/actions, package/build/timeline sections, history loading, and monitor/upstream refresh orchestration now live in focused submodules.
- `src/ui/saved_page.rs`: 771 → 468 lines. Settings and backup import/export were split into dedicated modules in the preceding extraction.
- Issue #73 was updated to reflect the completed module split.

## Project Details UI cleanup after 7a5516f5 (2026-12-07)

| Commit SHA | Subject | CI result / workflow run |
|---|---|---|
| 361ba65 | docs: record completed project details module refactor | green (#47685017784) |
| efee77a | docs: correct project details file size in audit | green (#47685112430) |
| 68f4be9 | ui: compact project details header metadata | green (#47797277985) |
| f176a4c | ui: group project health and compact package filters | green (#47797313613) |
| 759f2f3 | fix: wrap project actions to prevent window widening | red (#47798637346) |
| fba5954 | fix(project-details): use FlowBox insert for action controls | green (#47798980397) |
| 86b06ce | ui: use native libadwaita project health rows | red (#47799275950) |
| cd7dc36 | ui: use native libadwaita project health rows | red (#47799285118) |
| 3fb7ed4 | ui: use native libadwaita project health rows | red (#47799296737) |
| 33dd04e | ui: use native libadwaita project health rows | red (#47799306468) |
| a6e6bdd | ui: reduce empty space in build target matrix | red (#47799342973) |
| 31198b6 | ui: use native libadwaita project metadata rows | red (#47799371660) |
| 6152663 | ui: simplify project actions into primary and overflow controls | red (#47799426966) |
| 14fcb7f | ui: simplify build matrix into compact status table | red (#47799477474) |
| 936b883 | style(project-details): format extracted sections module | red (#47802478543) |
| e70d895 | fix(project-details): complete ActionRow refactor for status rows | green (#47802749355) |
| c2d16ad | fix(upstream): treat upcoming GitLab releases as not-yet-stable | green (#47805386791) |

### Red-run diagnosis and follow-up

- 759f2f3 failed the unit-test step; fba5954 passed the full CI workflow.
- 86b06ce through 14fcb7f each failed the formatting step (`cargo fmt --check`) as successive UI refactors introduced fresh rustfmt differences; 936b883 addressed formatting but failed the unit-test step. e70d895 completed the ActionRow refactor and passed formatting, unit tests, compilation, and Clippy.
- CodeQL passed for 361ba65 through e70d895. CodeQL for c2d16ad was still running at audit time and remains pending.
- During this audit, a local full-suite run flaked once spawning the fake dnf/rpm/pkexec executables (`ExecutableFileBusy`); the test passed solo and on rerun, and CI was green. A bounded spawn retry lands with this ledger update.
