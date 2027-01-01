# Tested experimental to main promotion

When a merge pushes to `experimental`, including a documentation-only PR,
`.github/workflows/promotion-observer.yml` records a read-only successful push
run. `.github/workflows/promote.yml` consumes its completed
`workflow_run` from the repository default branch and explicitly checks out the
promotion helper from `refs/heads/main`. The trusted helper resolves the observer
SHA through GitHub's associated-PR API to exactly one live, same-repository merged
source PR. The PR merge SHA must equal the pushed SHA and still be the
`experimental` tip. It creates or reuses exactly one open, non-draft,
same-repository pull request from `experimental` to `main`. A fork, stale tip,
conflicting pull request, or ambiguous duplicate stops promotion.

Promotion stays disabled until the helper and both workflow files have first
landed on `main` through an ordinary pull request with full equivalent CI. Missing
`refs/heads/main` helper code fails checkout or the helper-ref check; it never
falls back to experimental or an incoming branch.

The promotion writer reads that pull request's current head and base, synthetic
merge commit, and merge tree. It dispatches `.github/workflows/ci.yml` from
`main` with the exact `promotion_pr`, `promotion_head`, `promotion_base`, and
`promotion_tree`, and `promotion_merge_sha` tuple. CI rejects any workflow run whose definition ref is not
`refs/heads/main` or whose workflow SHA differs from the exact main base. It
re-reads the live pull request, both branch tips, and merge tree before checking
out the immutable synthetic merge commit for the full main suite. Experimental
workflow files cannot define or fake the promotion proof.

The final dynamic proof is named `promotion proof pr=<n> head=<sha> base=<sha>
tree=<tree> merge=<sha>`. It depends on every enabled full job, including Windows and Linux
workspace checks, all example tests, the test-count gate, the macOS tests and app
bundle, WebAssembly, AppImage, and supply-chain checks. `Promotion gate` explicitly
fails on missing, failed, skipped, or cancelled suite evidence. The writer checks
the exact proof, gate, and each expected job through GitHub's live run and job APIs;
it does not use a check summary as evidence.

Before merge, the writer rechecks the pull request, branch tips, synthetic merge
commit SHA and tree, and the proof run. A changed synthetic merge SHA fails even
when the replacement commit has the same tree. It merges through the normal pull request API
with the expected `experimental` head SHA, leaving repository protections in
force. The preparation and merge jobs have only the write scopes each needs;
`actions: write` is confined to the CI dispatch job. A failed or stale run leaves
the pull request open. Retries must be serialized; ambiguous concurrent proof
runs fail closed. Promotion creates no tags or deployments and does not bypass
review or branch protection.

GitHub's merge API accepts an expected head SHA but does not atomically bind the
base SHA. The base can move between the final tip read and merge request;
configured branch protection remains the enforcement point for that race.
