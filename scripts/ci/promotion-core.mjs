/* Promotion validation, proof selection, and merge policy. */
const MAX_PR_PREPARE_ATTEMPTS = 6
const PR_PREPARE_DELAY_MS = 5_000
const MAX_CI_POLL_ATTEMPTS = 180
const CI_POLL_DELAY_MS = 60_000

export class PromotionError extends Error {
  /** Creates a stable, non-sensitive promotion guard error for callers and tests. */
  constructor(code, message) {
    super(message)
    this.name = 'PromotionError'
    this.code = code
  }
}

export const fail = (code, message) => { throw new PromotionError(code, message) }
const fullName = (value) => typeof value === 'string' ? value.toLowerCase() : ''
export const sameRepository = (actual, expected) => fullName(actual) === fullName(expected)
export const isSha = (value) => typeof value === 'string' && /^[0-9a-f]{40}$/i.test(value)
const isWorkflowPath = (path, expected) => path === expected || path?.startsWith(`${expected}@refs/heads/`)
const result = (status, extra = {}) => ({ status, ...extra })

export const validateHelperRef = (ref) => {
  if (ref !== 'refs/heads/main') fail('untrusted_helper', 'Promotion helper must be checked out from refs/heads/main.')
}

export const sourcePullRequestForExperimentalPush = (run, repository, prs, experimentalBranch) => {
  if (run?.event !== 'push' || run.head_branch !== experimentalBranch ||
      !sameRepository(run.head_repository?.full_name, repository) || !isSha(run.head_sha)) {
    fail('invalid_event', 'Trusted writer requires a same-repository push to experimental.')
  }
  if (prs.length >= 100) fail('invalid_event', 'Source PR lookup may be incomplete; refusing ambiguous event identity.')
  const sources = prs.filter((pr) => pr.state === 'closed' && !!pr.merged_at &&
    pr.base?.ref === experimentalBranch &&
    sameRepository(pr.base?.repo?.full_name, repository) && sameRepository(pr.head?.repo?.full_name, repository) &&
    pr.merge_commit_sha === run.head_sha)
  if (sources.length !== 1) fail('invalid_event', `Expected one live merged source PR for push SHA; found ${sources.length}.`)
  return { ...sources[0], merged: true }
}

const validateTrigger = (event, repository, config) => {
  if (event?.eventName !== 'pull_request' || event.action !== 'closed' || !event.pull_request) {
    fail('invalid_event', 'Promotion requires a closed pull request event.')
  }

  const sourcePr = event.pull_request
  if (!sameRepository(event.repository?.full_name, repository) || event.repository?.fork === true ||
      !sameRepository(sourcePr.head?.repo?.full_name, repository) ||
      !sameRepository(sourcePr.base?.repo?.full_name, repository)) {
    fail('foreign_repository', 'Promotion accepts only same-repository pull requests.')
  }
  if (!sourcePr.merged || !sourcePr.merged_at || sourcePr.state !== 'closed' ||
      sourcePr.base?.ref !== config.experimentalBranch) {
    fail('not_merged', 'Only a merged pull request into the experimental branch can start promotion.')
  }
  if (!Number.isSafeInteger(sourcePr.number) || sourcePr.number < 1 || !isSha(sourcePr.merge_commit_sha)) {
    fail('invalid_event', 'The merged source pull request has no valid merge commit identity.')
  }
  return sourcePr
}

const assertPromotionPullRequest = (pr, repository, config, headSha, baseSha) => {
  if (!pr || pr.state !== 'open' || pr.draft || pr.merged) {
    fail(pr?.draft ? 'draft' : 'stale_candidate', 'The promotion pull request is not an open, ready pull request.')
  }
  if (!sameRepository(pr.head?.repo?.full_name, repository) || !sameRepository(pr.base?.repo?.full_name, repository)) {
    fail('fork', 'The promotion pull request must use branches in this repository.')
  }
  if (pr.head.ref !== config.experimentalBranch) {
    fail('wrong_head', `The promotion pull request must use ${config.experimentalBranch} as its head.`)
  }
  if (pr.base.ref !== config.defaultBranch) {
    fail('wrong_base', `The promotion pull request must target ${config.defaultBranch} from ${config.experimentalBranch}.`)
  }
  if (pr.head.sha !== headSha || pr.base.sha !== baseSha) {
    fail('stale_candidate', 'The promotion pull request head or base changed during validation.')
  }
  if (pr.mergeable === false) fail('stale_candidate', 'The promotion pull request is not mergeable.')
  if (!Number.isSafeInteger(pr.number) || pr.number < 1) fail('stale_candidate', 'Promotion pull request number is invalid.')
}

const getPreparedPromotionPr = async (number, repository, config, headSha, baseSha, deps) => {
  for (let attempt = 0; attempt < MAX_PR_PREPARE_ATTEMPTS; attempt += 1) {
    const pr = await deps.github.getPullRequest(number)
    assertPromotionPullRequest(pr, repository, config, headSha, baseSha)
    if (isSha(pr.merge_commit_sha) && pr.mergeable === true) return pr
    await deps.sleep(PR_PREPARE_DELAY_MS)
  }
  fail('no_merge_candidate', 'GitHub did not prepare a merge candidate within the bounded wait.')
}

const proofJobName = (inputs, config) =>
  `${config.promotionProofPrefix} pr=${inputs.promotion_pr} head=${inputs.promotion_head} base=${inputs.promotion_base} tree=${inputs.promotion_tree} merge=${inputs.promotion_merge_sha}`

const requireSuccessfulJob = (jobs, name, missingCode, failedCode) => {
  const matches = jobs.filter((job) => job.name === name)
  if (matches.length !== 1) fail(missingCode, `Expected one CI job named ${name}; found ${matches.length}.`)
  if (matches[0].status !== 'completed' || matches[0].conclusion !== 'success') {
    fail(failedCode, `CI job ${name} did not complete successfully.`)
  }
}

const verifyRun = async (run, inputs, expectedSourceSha, config, deps) => {
  if (!isWorkflowPath(run.path, config.ciWorkflow.path) || run.event !== 'workflow_dispatch' ||
      run.head_branch !== config.defaultBranch || run.head_sha !== expectedSourceSha ||
      !Number.isSafeInteger(run.run_attempt) || run.run_attempt < 1) return false
  if (run.status !== 'completed') return false
  const jobs = await deps.github.getWorkflowRunJobs(run.id)
  const expectedProof = proofJobName(inputs, config)
  const proofs = jobs.filter((job) => job.name === expectedProof)
  if (proofs.length > 1) fail('duplicate_promotion', `CI run ${run.id} has duplicate promotion proof jobs.`)
  if (proofs.length === 0) return false
  requireSuccessfulJob(jobs, expectedProof, 'proof_missing', 'proof_failed')
  requireSuccessfulJob(jobs, config.gateJobName, 'proof_missing', 'proof_failed')
  for (const name of config.requiredJobNames) {
    requireSuccessfulJob(jobs, name, 'proof_missing', 'proof_failed')
  }
  if (!proofs[0].check_run_url) fail('proof_missing', 'The promotion proof has no live check-run identity.')
  const check = await deps.github.getCheckRun(proofs[0].check_run_url)
  if (check.name !== expectedProof || check.status !== 'completed' || check.conclusion !== 'success') {
    fail('proof_failed', 'The exact promotion proof check is missing or not successful.')
  }
  if (run.conclusion !== 'success') fail('run_failed', `CI workflow run ${run.id} did not complete successfully.`)
  return true
}

const findProofRun = async (dispatchTime, inputs, expectedSourceSha, config, deps) => {
  for (let poll = 0; poll < MAX_CI_POLL_ATTEMPTS; poll += 1) {
    const runs = await deps.github.listWorkflowRuns({
      workflow: config.ciWorkflow.file,
      event: 'workflow_dispatch',
      branch: config.defaultBranch,
      createdAfter: new Date(dispatchTime).toISOString(),
    })
    const candidates = runs.filter((run) => {
      const startedAt = Date.parse(run.run_started_at ?? run.created_at ?? '')
      return Number.isFinite(startedAt) && startedAt >= dispatchTime &&
        run.path && isWorkflowPath(run.path, config.ciWorkflow.path) &&
        run.event === 'workflow_dispatch' && run.head_branch === config.defaultBranch &&
        run.head_sha === expectedSourceSha
    })
    const runIds = new Set(candidates.map((run) => run.id))
    if (runIds.size > 1) {
      fail('duplicate_promotion', 'Distinct promotion CI run IDs make the proof ambiguous, regardless of their outcomes.')
    }
    if (candidates.length > 0) {
      const attempts = candidates.map((run) => run.run_attempt)
      if (attempts.some((attempt) => !Number.isSafeInteger(attempt) || attempt < 1) ||
          new Set(attempts).size !== attempts.length) {
        fail('duplicate_promotion', 'Promotion CI retry attempts are missing or ambiguous.')
      }
      const latest = candidates.reduce((best, run) => run.run_attempt > best.run_attempt ? run : best)
      if (latest.status === 'completed') {
        if (await verifyRun(latest, inputs, expectedSourceSha, config, deps)) return latest
        fail('proof_missing', 'The latest promotion CI run has no exact successful proof.')
      }
    }
    await deps.sleep(CI_POLL_DELAY_MS)
  }
  fail('run_timeout', 'No exact successful main CI proof arrived before the bounded wait expired.')
}

/**
 * Promotes one exact experimental candidate after a validated full CI dispatch.
 * @param {object} event A normalized closed, merged source pull-request event.
 * @param {object} deps Repository-specific config, provider methods, clock and sleeper.
 * @returns {Promise<{status: string, pr: number|null, runId: number|null, mergeSha: string|null}>}
 * @throws {PromotionError} When source identity, candidate freshness or CI evidence is unsafe.
 */
const validateConfig = (deps) => {
  const config = deps.config
  if (!config?.experimentalBranch || !config?.defaultBranch || !config?.ciWorkflow?.file ||
      !config?.ciWorkflow?.path || !config?.gateJobName || !config?.promotionProofPrefix) {
    fail('invalid_config', 'Promotion requires explicit branch, workflow, gate and proof names.')
  }
  return config
}

const validateSource = async (event, deps, config) => {
  const repository = deps.repository
  const sourceEventPr = validateTrigger(event, repository, config)
  const sourcePr = await deps.github.getPullRequest(sourceEventPr.number)
  if (sourcePr?.state !== 'closed' || !sourcePr.merged_at ||
      sourcePr.merge_commit_sha !== sourceEventPr.merge_commit_sha ||
      sourcePr.head?.sha !== sourceEventPr.head?.sha || sourcePr.base?.ref !== config.experimentalBranch ||
      !sameRepository(sourcePr.head?.repo?.full_name, repository) ||
      !sameRepository(sourcePr.base?.repo?.full_name, repository)) {
    fail('not_merged', 'The live source pull request no longer matches the merged experimental event.')
  }
  const current = await deps.github.getBranchHeads()
  if (!isSha(current[config.experimentalBranch]) || !isSha(current[config.defaultBranch])) {
    fail('stale_candidate', 'Could not read current branch heads.')
  }
  if (current[config.experimentalBranch] !== sourcePr.merge_commit_sha) {
    return result('stale', { reason: 'experimental advanced after the source pull request merged.' })
  }
  return { repository, sourcePr, current }
}

export async function preparePromotion(event, deps) {
  const config = validateConfig(deps)
  const validated = await validateSource(event, deps, config)
  if (validated.status === 'stale') return validated
  const { repository, current } = validated
  let candidates = await deps.github.listOpenPullRequests({ head: config.experimentalBranch, base: config.defaultBranch })
  if (candidates.length > 1) fail('duplicate_promotion', 'More than one open experimental-to-main pull request exists.')

  const [experimentalCommit, mainCommit] = await Promise.all([
    deps.github.getCommit(current[config.experimentalBranch]),
    deps.github.getCommit(current[config.defaultBranch]),
  ])
  if (experimentalCommit.tree?.sha === mainCommit.tree?.sha) {
    return result('no_change', { pr: null, runId: null, mergeSha: null })
  }

  let pr = candidates[0]
  if (!pr) {
    try {
      pr = await deps.github.createPullRequest({
        head: config.experimentalBranch,
        base: config.defaultBranch,
        title: '[CI-FARWAKE-PROMOTE] Promote experimental to main',
        body: 'This repository-owned pull request synchronizes the tested experimental branch into main. The promotion workflow validates the exact merge candidate through full main CI before merging through repository protections.',
      })
    } catch (error) {
      candidates = await deps.github.listOpenPullRequests({ head: config.experimentalBranch, base: config.defaultBranch })
      if (candidates.length !== 1) throw error
      pr = candidates[0]
    }
  }

  const firstPr = await getPreparedPromotionPr(pr.number, repository, config,
    current[config.experimentalBranch], current[config.defaultBranch], deps)
  const candidate = await deps.github.getCommit(firstPr.merge_commit_sha)
  const inputs = {
    promotion_pr: String(firstPr.number),
    promotion_head: firstPr.head.sha,
    promotion_base: firstPr.base.sha,
    promotion_tree: candidate.tree?.sha ?? '',
    promotion_merge_sha: firstPr.merge_commit_sha,
  }
  if (!isSha(inputs.promotion_tree) || !isSha(inputs.promotion_merge_sha) || candidate.sha !== inputs.promotion_merge_sha) {
    fail('no_merge_candidate', 'GitHub did not provide the exact promotion merge commit and tree.')
  }
  return {
    status: 'ready', pr: firstPr.number, head: inputs.promotion_head, base: inputs.promotion_base,
    tree: inputs.promotion_tree, mergeSha: firstPr.merge_commit_sha,
  }
}

export async function dispatchPromotion(prepared, deps) {
  const config = validateConfig(deps)
  const current = await deps.github.getBranchHeads()
  const livePr = await getPreparedPromotionPr(prepared.pr, deps.repository, config, prepared.head, prepared.base, deps)
  const candidate = await deps.github.getCommit(livePr.merge_commit_sha)
  if (current[config.experimentalBranch] !== prepared.head || current[config.defaultBranch] !== prepared.base ||
      livePr.merge_commit_sha !== prepared.mergeSha || candidate.sha !== prepared.mergeSha ||
      candidate.tree?.sha !== prepared.tree) {
    fail('stale_candidate', 'Promotion candidate changed before CI dispatch.')
  }
  const inputs = {
    promotion_pr: String(prepared.pr), promotion_head: prepared.head,
    promotion_base: prepared.base, promotion_tree: prepared.tree,
    promotion_merge_sha: prepared.mergeSha,
  }
  // GitHub's `created` query and workflow run timestamps have one-second precision.
  const dispatchTime = Math.floor(deps.now() / 1000) * 1000
  await deps.github.dispatchWorkflow({ workflow: config.ciWorkflow.file, ref: config.defaultBranch, inputs })
  const proofRun = await findProofRun(dispatchTime, inputs, prepared.base, config, deps)
  proofRun.dispatchTime = dispatchTime
  return proofRun
}

export async function mergePromotion(prepared, proofRunId, dispatchTime, deps) {
  const config = validateConfig(deps)
  const current = await deps.github.getBranchHeads()
  const firstPr = await getPreparedPromotionPr(prepared.pr, deps.repository, config, prepared.head, prepared.base, deps)
  const candidate = await deps.github.getCommit(firstPr.merge_commit_sha)
  const inputs = {
    promotion_pr: String(prepared.pr), promotion_head: prepared.head,
    promotion_base: prepared.base, promotion_tree: prepared.tree,
    promotion_merge_sha: prepared.mergeSha,
  }
  if (current[config.experimentalBranch] !== prepared.head || current[config.defaultBranch] !== prepared.base ||
      firstPr.merge_commit_sha !== prepared.mergeSha || candidate.sha !== prepared.mergeSha ||
      candidate.tree?.sha !== prepared.tree) {
    fail('merge_race', 'A branch or merge-candidate change invalidated the successful CI proof.')
  }
  const proofRun = await deps.github.getWorkflowRun(proofRunId)
  if (!await verifyRun(proofRun, inputs, prepared.base, config, deps)) {
    fail('proof_missing', 'The exact CI proof is no longer available on the current run attempt.')
  }
  const latestProofRun = await findProofRun(dispatchTime, inputs, prepared.base, config, deps)
  if (latestProofRun.id !== proofRunId) fail('duplicate_promotion', 'A newer or duplicate promotion proof run appeared before merge.')
  let merge
  try {
    merge = await deps.github.mergePullRequest(firstPr.number, { sha: prepared.head, method: 'merge' })
  } catch {
    fail('merge_race', 'GitHub rejected the expected-head merge request; the candidate may have moved.')
  }
  return result('merged', { pr: firstPr.number, runId: proofRun.id, mergeSha: merge.sha })
}

export async function runPromotion(event, deps) {
  const prepared = await preparePromotion(event, deps)
  if (prepared.status !== 'ready') return prepared
  const proofRun = await dispatchPromotion(prepared, deps)
  return mergePromotion(prepared, proofRun.id, proofRun.dispatchTime, deps)
}
