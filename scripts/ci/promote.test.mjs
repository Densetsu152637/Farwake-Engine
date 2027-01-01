import assert from 'node:assert/strict';
import test from 'node:test';

import { runPromotion, sourcePullRequestForExperimentalPush, validateHelperRef } from './promote.mjs';

const repo = 'Densetsu152637/Farwake-Engine';
const head = '1111111111111111111111111111111111111111';
const base = '2222222222222222222222222222222222222222';
const merge = '3333333333333333333333333333333333333333';
const otherMerge = '6666666666666666666666666666666666666666';
const tree = '4444444444444444444444444444444444444444';
const mainTree = '7777777777777777777777777777777777777777';
const experimentalTip = '5555555555555555555555555555555555555555';
const runId = 73;

const sourcePr = (overrides = {}) => ({
  number: 17, state: 'closed', merged: true, merged_at: '2027-01-01T00:00:00Z',
  merge_commit_sha: experimentalTip,
  head: { ref: 'feature/topic', sha: head, repo: { full_name: repo } },
  base: { ref: 'experimental', sha: base, repo: { full_name: repo } },
  ...overrides,
});
const event = (repository = { full_name: repo, fork: false }) => ({
  eventName: 'pull_request', action: 'closed', repository,
  pull_request: sourcePr(),
});

const pr = (overrides = {}) => ({
  number: 42, state: 'open', draft: false, merged: false, mergeable: true,
  head: { ref: 'experimental', sha: experimentalTip, repo: { full_name: repo } },
  base: { ref: 'main', sha: base, repo: { full_name: repo } }, merge_commit_sha: merge,
  ...overrides,
});

const proofName = () => `promotion proof pr=42 head=${experimentalTip} base=${base} tree=${tree} merge=${merge}`;
const requiredNames = [
  'Promotion gate', 'Format and Clippy (Windows)', 'Workspace tests (Windows)',
  'Example tests (desktop-2d)', 'Example tests (first-project)',
  'Example tests (native-extension)', 'Example tests (programmable-world)',
  'Example tests (moving-entity)', 'Test count gate', 'Workspace check (Linux)',
  'Workspace tests (Linux)', 'AppImage (Linux)', 'Workspace tests (macOS)',
  'App bundle (macOS)', 'Portable library compile (WebAssembly)', 'Supply chain (cargo-deny)',
];
const successfulJobs = () => [proofName(), ...requiredNames].map((name) => ({
  name, status: 'completed', conclusion: 'success',
  ...(name.startsWith('promotion proof') ? { check_run_url: 'check-proof-1' } : {}),
}));
const dispatchRun = (overrides = {}) => ({
  id: runId, head_sha: base, event: 'workflow_dispatch', branch: 'main', head_branch: 'main',
  status: 'completed', conclusion: 'success', path: '.github/workflows/ci.yml', run_attempt: 1,
  created_at: new Date(Date.parse('2027-01-01T00:00:01Z') + ((overrides.id ?? runId) - runId) * 10000).toISOString(),
  run_started_at: new Date(Date.parse('2027-01-01T00:00:01Z') + ((overrides.id ?? runId) - runId) * 10000).toISOString(),
  updated_at: new Date(Date.parse('2027-01-01T00:00:06Z') + ((overrides.id ?? runId) - runId) * 10000).toISOString(),
  ...overrides,
});

function fixture(overrides = {}) {
  const calls = [];
  const state = {
    repository: { full_name: repo, fork: false },
    branchMain: { name: 'main', sha: base },
    branchExperimental: { name: 'experimental', sha: experimentalTip },
    prs: [pr()], currentPr: pr(), sourcePr: sourcePr(), runs: [dispatchRun()], jobs: successfulJobs(),
    ...overrides,
  };
  const github = {
    async getRepository(...args) { calls.push(['getRepository', ...args]); return state.repository; },
    async getBranchHeads() {
      calls.push(['getBranchHeads']);
      return { main: state.branchMain.sha, experimental: state.branchExperimental.sha };
    },
    async getBranch(...args) {
      calls.push(['getBranch', ...args]);
      return args[0] === 'main' ? state.branchMain : state.branchExperimental;
    },
    async listOpenPullRequests(...args) { calls.push(['listOpenPullRequests', ...args]); return state.prs; },
    async getPullRequest(...args) {
      calls.push(['getPullRequest', ...args]);
      return args[0] === state.sourcePr.number ? state.sourcePr : state.currentPr;
    },
    async getCommit(...args) {
      calls.push(['getCommit', ...args]);
      return { sha: args[0], tree: { sha: args[0] === base ? mainTree : tree } };
    },
    async createPullRequest(...args) {
      calls.push(['createPullRequest', ...args]);
      state.prs = [state.currentPr];
      return state.currentPr;
    },
    async dispatchWorkflow(...args) { calls.push(['dispatchWorkflow', ...args]); return { status: 'dispatched' }; },
    async listWorkflowRuns(...args) { calls.push(['listWorkflowRuns', ...args]); return state.runs; },
    async getWorkflowRun(...args) {
      calls.push(['getWorkflowRun', ...args]);
      return state.runs.filter((run) => run.id === args[0])
        .reduce((latest, run) => run.run_attempt > latest.run_attempt ? run : latest);
    },
    async getWorkflowRunJobs(...args) { calls.push(['getWorkflowRunJobs', ...args]); return state.jobs; },
    async getCheckRun(...args) {
      calls.push(['getCheckRun', ...args]);
      return { name: proofName(), status: 'completed', conclusion: 'success' };
    },
    async mergePullRequest(...args) {
      calls.push(['mergePullRequest', ...args]);
      state.prs = [];
      state.branchMain = { name: 'main', sha: experimentalTip };
      return { merged: true };
    },
  };
  const config = {
    experimentalBranch: 'experimental', defaultBranch: 'main',
    ciWorkflow: { file: 'ci.yml', path: '.github/workflows/ci.yml' },
    gateJobName: 'Promotion gate', promotionProofPrefix: 'promotion proof', requiredJobNames: requiredNames,
  };
  return { calls, state, deps: { repository: repo, config, github,
    now: () => Date.parse('2027-01-01T00:00:00Z'),
    sleep: async (ms) => calls.push(['sleep', ms]), log: () => {} } };
}

const run = (f, input = event(f.state.repository)) => runPromotion(input, f.deps);
const errorCode = (code) => (error) => error?.code === code;
const count = (calls, name) => calls.filter(([method]) => method === name).length;

test('trusted helper is bound to main and fails closed when absent', () => {
  assert.equal(validateHelperRef('refs/heads/main'), undefined);
  assert.throws(() => validateHelperRef('refs/heads/experimental'), (error) => error.code === 'untrusted_helper');
  assert.throws(() => validateHelperRef(undefined), (error) => error.code === 'untrusted_helper');
});

test('successful experimental push resolves exactly one same-repository merged PR by merge SHA', () => {
  const run = { event: 'push', head_branch: 'experimental', head_sha: experimentalTip,
    head_repository: { full_name: repo } };
  const source = sourcePullRequestForExperimentalPush(run, repo, [sourcePr()], 'experimental');
  assert.equal(source.number, 17);
  assert.equal(source.merged, true);
  for (const [badRun, prs] of [
    [{ ...run, event: 'pull_request' }, [sourcePr()]],
    [{ ...run, head_branch: 'feature/topic' }, [sourcePr()]],
    [{ ...run, head_repository: { full_name: 'fork/repo' } }, [sourcePr()]],
    [run, [sourcePr({ merge_commit_sha: otherMerge })]],
    [run, [sourcePr(), sourcePr({ number: 18 })]],
    [run, []],
  ]) {
    assert.throws(() => sourcePullRequestForExperimentalPush(badRun, repo, prs, 'experimental'),
      (error) => error.code === 'invalid_event');
  }
});

test('valid source creates one exact main PR, dispatches full CI proof, and merges at the expected head', async () => {
  const f = fixture({ prs: [] });
  await run(f);
  assert.equal(count(f.calls, 'createPullRequest'), 1);
  assert.equal(count(f.calls, 'dispatchWorkflow'), 1);
  assert.deepEqual(f.calls.find(([method]) => method === 'dispatchWorkflow')[1], {
    workflow: 'ci.yml', ref: 'main',
    inputs: { promotion_pr: '42', promotion_head: experimentalTip, promotion_base: base,
      promotion_tree: tree, promotion_merge_sha: merge },
  });
  assert.deepEqual(f.calls.find(([method]) => method === 'mergePullRequest').slice(1), [42, { sha: experimentalTip, method: 'merge' }]);
});

test('no-change and an existing promotion are idempotent', async (t) => {
  await t.test('no change does not open, dispatch, or merge', async () => {
    const f = fixture({ branchMain: { name: 'main', sha: experimentalTip }, prs: [] });
    assert.deepEqual(await run(f), { status: 'no_change', pr: null, runId: null, mergeSha: null });
    assert.equal(count(f.calls, 'createPullRequest'), 0);
    assert.equal(count(f.calls, 'dispatchWorkflow'), 0);
    assert.equal(count(f.calls, 'mergePullRequest'), 0);
  });
  await t.test('existing promotion is reused', async () => {
    const f = fixture();
    await run(f);
    assert.equal(count(f.calls, 'createPullRequest'), 0);
    assert.equal(count(f.calls, 'dispatchWorkflow'), 1);
    assert.equal(count(f.calls, 'mergePullRequest'), 1);
  });
  await t.test('replaying the same merged source event does not create a second promotion', async () => {
    const f = fixture({ prs: [] });
    await run(f);
    await run(f);
    assert.equal(count(f.calls, 'createPullRequest'), 1);
    assert.equal(count(f.calls, 'dispatchWorkflow'), 1);
    assert.equal(count(f.calls, 'mergePullRequest'), 1);
  });
});

test('rejects wrong trigger identity before any API effects', async (t) => {
  const variants = [
    ['wrong trigger', (x) => ({ ...x, eventName: 'workflow_run' })],
    ['wrong action', (x) => ({ ...x, action: 'opened' })],
    ['not merged', (x) => ({ ...x, pull_request: sourcePr({ merged: false }) }), 'not_merged'],
    ['wrong base', (x) => ({ ...x, pull_request: sourcePr({ base: { ref: 'main', sha: base, repo: { full_name: repo } } }) }), 'not_merged'],
    ['missing merge commit', (x) => ({ ...x, pull_request: sourcePr({ merge_commit_sha: null }) })],
    ['foreign source', (x) => ({ ...x, pull_request: sourcePr({ head: { ref: 'topic', sha: head, repo: { full_name: 'other/fork' } } }) }), 'foreign_repository'],
  ];
  for (const [name, mutate, code = 'invalid_event'] of variants) await t.test(name, async () => {
    const f = fixture();
    await assert.rejects(run(f, mutate(event())), errorCode(code));
    assert.equal(f.calls.length, 0);
  });
});

test('a newer experimental head superseding the successful source run blocks PR creation', async () => {
  const f = fixture({ branchExperimental: { name: 'experimental', sha: base } });
  assert.deepEqual(await run(f), {
    status: 'stale', reason: 'experimental advanced after the source pull request merged.',
  });
  assert.equal(count(f.calls, 'createPullRequest'), 0);
  assert.equal(count(f.calls, 'dispatchWorkflow'), 0);
  assert.equal(count(f.calls, 'mergePullRequest'), 0);
});

test('the live source PR must still match the merged event identity', async () => {
  const f = fixture({ sourcePr: sourcePr({ merge_commit_sha: base }) });
  await assert.rejects(run(f));
  assert.equal(count(f.calls, 'createPullRequest'), 0);
  assert.equal(count(f.calls, 'dispatchWorkflow'), 0);
  assert.equal(count(f.calls, 'mergePullRequest'), 0);
});

test('foreign, forked, wrong-base/head, draft, ambiguous, or candidate-less PRs cannot dispatch', async (t) => {
  const cases = [
    ['foreign repository', { repository: { full_name: 'other/repo', fork: false } }, 'foreign_repository'],
    ['fork', { repository: { full_name: repo, fork: true } }, 'foreign_repository'],
    ['wrong base', { currentPr: pr({ base: { ref: 'release/0.2.1', sha: base, repo: { full_name: repo } } }) }, 'wrong_base'],
    ['wrong head', { currentPr: pr({ head: { ref: 'dependency', sha: head, repo: { full_name: repo } } }) }, 'wrong_head'],
    ['draft', { currentPr: pr({ draft: true }) }, 'draft'],
    ['missing merge candidate', { currentPr: pr({ merge_commit_sha: null }) }, 'no_merge_candidate'],
    ['duplicate PRs', { prs: [pr(), pr({ number: 43 })] }, 'duplicate_promotion'],
  ];
  for (const [name, state, code] of cases) await t.test(name, async () => {
    const f = fixture(state);
    await assert.rejects(run(f), errorCode(code));
    assert.equal(count(f.calls, 'dispatchWorkflow'), 0);
    assert.equal(count(f.calls, 'mergePullRequest'), 0);
  });
});

test('only one exact, completed, successful CI dispatch can authorize a merge', async (t) => {
  const cases = [
    ['missing run', { runs: [] }, 'run_timeout'],
    ['wrong SHA', { runs: [dispatchRun({ head_sha: experimentalTip })] }, 'run_timeout'],
    ['candidate-branch workflow cannot prove promotion', { runs: [dispatchRun({ branch: 'experimental', head_branch: 'experimental', head_sha: experimentalTip })] }, 'run_timeout'],
    ['duplicate runs', { runs: [dispatchRun(), dispatchRun({ id: runId + 1 })] }, 'duplicate_promotion'],
    ['failed run', { runs: [dispatchRun({ conclusion: 'failure' })] }, 'run_failed'],
    ['pending run', { runs: [dispatchRun({ status: 'in_progress', conclusion: null })] }, 'run_timeout'],
    ['wrong workflow path', { runs: [dispatchRun({ path: '.github/workflows/experimental.yml' })] }, 'run_timeout'],
    ['latest failed retry cannot reuse an older success', { runs: [dispatchRun(), dispatchRun({ id: runId + 1, status: 'completed', conclusion: 'failure' })] }, 'duplicate_promotion'],
    ['later successful distinct run ID cannot replace failed run', { runs: [
      dispatchRun({ conclusion: 'failure' }), dispatchRun({ id: runId + 1, status: 'completed', conclusion: 'success' }),
    ] }, 'duplicate_promotion'],
    ['overlapping retry is ambiguous', { runs: [dispatchRun({ status: 'in_progress', conclusion: null }), dispatchRun({ id: runId + 1, status: 'in_progress', conclusion: null })] }, 'duplicate_promotion'],
  ];
  for (const [name, state, code] of cases) await t.test(name, async () => {
    const f = fixture(state);
    await assert.rejects(run(f), errorCode(code));
    assert.equal(count(f.calls, 'mergePullRequest'), 0);
  });
});

test('a successful latest proof attempt after an earlier failed proof is eligible', async () => {
  const f = fixture({ runs: [
    dispatchRun({ id: runId, conclusion: 'failure', run_attempt: 1 }),
    dispatchRun({ id: runId, run_attempt: 2 }),
  ] });
  await run(f);
  assert.equal(count(f.calls, 'mergePullRequest'), 1);
});

test('missing, failed, or skipped required proof, gate, and lane jobs cannot merge', async (t) => {
  const cases = [
    ['missing exact proof job', (jobs) => jobs.filter((job) => !job.name.startsWith('promotion proof')), 'proof_missing'],
    ['proof for another resulting tree', (jobs) => jobs.map((job) => job.name.startsWith('promotion proof') ? { ...job, name: job.name.replace(tree, base) } : job), 'proof_missing'],
    ['proof for another merge commit', (jobs) => jobs.map((job) => job.name.startsWith('promotion proof') ? { ...job, name: job.name.replace(merge, otherMerge) } : job), 'proof_missing'],
    ['failed proof job', (jobs) => jobs.map((job) => job.name.startsWith('promotion proof') ? { ...job, conclusion: 'failure' } : job), 'proof_failed'],
    ['missing gate', (jobs) => jobs.filter((job) => job.name !== 'Promotion gate'), 'proof_missing'],
    ['failed gate', (jobs) => jobs.map((job) => job.name === 'Promotion gate' ? { ...job, conclusion: 'failure' } : job), 'proof_failed'],
    ['skipped proof', (jobs) => jobs.map((job) => job.name.startsWith('promotion proof') ? { ...job, conclusion: 'skipped' } : job), 'proof_failed'],
    ['skipped gate', (jobs) => jobs.map((job) => job.name === 'Promotion gate' ? { ...job, conclusion: 'skipped' } : job), 'proof_failed'],
    ['missing suite job', (jobs) => jobs.filter((job) => job.name !== 'Workspace tests (macOS)'), 'proof_missing'],
    ['failed suite job', (jobs) => jobs.map((job) => job.name === 'Workspace tests (Linux)' ? { ...job, conclusion: 'failure' } : job), 'proof_failed'],
    ['skipped suite job', (jobs) => jobs.map((job) => job.name === 'App bundle (macOS)' ? { ...job, conclusion: 'skipped' } : job), 'proof_failed'],
  ];
  for (const [name, mutate, code] of cases) await t.test(name, async () => {
    const f = fixture(); f.state.jobs = mutate(f.state.jobs);
    await assert.rejects(run(f), errorCode(code));
    assert.equal(count(f.calls, 'mergePullRequest'), 0);
  });
});

test('candidate movement during final recheck blocks merge; an expected-head conflict is reported', async (t) => {
  await t.test('stale live candidate', async () => {
    const f = fixture(); let promotionReads = 0;
    f.deps.github.getPullRequest = async (...args) => {
      f.calls.push(['getPullRequest', ...args]);
      if (args[0] === f.state.sourcePr.number) return f.state.sourcePr;
      promotionReads += 1;
      return promotionReads > 1 ? pr({ head: { ref: 'experimental', sha: base, repo: { full_name: repo } } }) : f.state.currentPr;
    };
    await assert.rejects(run(f), errorCode('stale_candidate'));
    assert.equal(count(f.calls, 'mergePullRequest'), 0);
  });
  await t.test('merge race', async () => {
    const f = fixture();
    f.deps.github.mergePullRequest = async (...args) => { f.calls.push(['mergePullRequest', ...args]); throw new Error('head changed'); };
    await assert.rejects(run(f), errorCode('merge_race'));
    assert.equal(count(f.calls, 'mergePullRequest'), 1);
  });
  await t.test('same tree with a different synthetic merge SHA cannot merge', async () => {
    const f = fixture(); let promotionReads = 0;
    f.deps.github.getPullRequest = async (...args) => {
      f.calls.push(['getPullRequest', ...args]);
      if (args[0] === f.state.sourcePr.number) return f.state.sourcePr;
      promotionReads += 1;
      return promotionReads >= 3 ? pr({ merge_commit_sha: otherMerge }) : f.state.currentPr;
    };
    await assert.rejects(run(f), errorCode('merge_race'));
    assert.equal(count(f.calls, 'mergePullRequest'), 0);
  });
});
