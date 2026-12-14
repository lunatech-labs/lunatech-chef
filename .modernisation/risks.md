# Risk register

Kept by the lead. One row per risk. Likelihood and impact: low, medium, high.

| ID | Risk | Likelihood | Impact | Mitigation | Owner | Status |
|---|---|---|---|---|---|---|
| RK-1-01 | A second, earlier modernisation of this same repository exists on `origin/modernisation-trial` (Tanguy Serrand, 2026-11-26 to 2026-12-04). There, gates 1 and 2 are signed and the target is Rust. This workspace was started independently on purpose (decision by Matheo Brise, 2026-12-14). The two efforts may diverge, duplicate work, or give the client two conflicting sets of decisions. | high | medium | Agree with Tanguy Serrand and the client's decider how the two efforts relate (Q-1-03). Do not copy IDs, golden data or decisions from the trial branch without saying where they came from. | Matheo Brise | open |
| RK-1-02 | Pushes to `production` deploy to Clever Cloud (CLAUDE.md, "Deployment"). A commit that reached `master` or `production` by mistake could ship modernisation files or changes. | low | high | `master`, `production` and `modernisation` are in `protectedBranches` of `guard.json`. Work only on `understand/`, `decide/`, `unit/`, `switch/`, `shared/` branches. | Matheo Brise | open |
| RK-1-03 | The Slack reminder and monthly report jobs talk to real external systems (Slack, email recipients). Running the legacy locally to capture golden data could send real messages. | medium | high | Before step 1 capture, confirm which jobs fire locally and with which credentials (Q-1-02). Never use production Slack or recipients. | Matheo Brise | open |
