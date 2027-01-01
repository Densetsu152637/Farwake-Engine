import { appendFile, readFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

import {
  dispatchPromotion, fail, isSha, mergePromotion, preparePromotion, sameRepository, validateHelperRef,
} from './promotion-core.mjs'
export { runPromotion, validateHelperRef } from './promotion-core.mjs'

const apiClient = ({ repository, token, apiUrl, config }) => {
  const root = `${apiUrl}/repos/${repository}`
  const request = async (path, options = {}) => {
    const response = await fetch(`${root}${path}`, {
      ...options,
      headers: {
        Accept: 'application/vnd.github+json',
        Authorization: `Bearer ${token}`,
        'X-GitHub-Api-Version': '2022-11-28',
        ...(options.body ? { 'Content-Type': 'application/json' } : {}),
        ...options.headers,
      },
    })
    if (!response.ok) {
      const detail = await response.text()
      throw new Error(`GitHub API ${options.method ?? 'GET'} ${path} returned ${response.status}: ${detail.slice(0, 500)}`)
    }
    return response.status === 204 ? null : response.json()
  }
  return {
    async getBranchHeads() {
      const [experimental, main] = await Promise.all([
        request(`/branches/${encodeURIComponent(config.experimentalBranch)}`),
        request(`/branches/${encodeURIComponent(config.defaultBranch)}`),
      ])
      return { [config.experimentalBranch]: experimental.commit.sha, [config.defaultBranch]: main.commit.sha }
    },
    getCommit: (sha) => request(`/commits/${encodeURIComponent(sha)}`),
    async listOpenPullRequests({ head, base }) {
      const owner = repository.split('/')[0]
      return request(`/pulls?state=open&head=${encodeURIComponent(`${owner}:${head}`)}&base=${encodeURIComponent(base)}&per_page=100`)
    },
    getPullRequest: (number) => request(`/pulls/${number}`),
    getPullRequestsForCommit: (sha) => request(`/commits/${encodeURIComponent(sha)}/pulls?per_page=100`),
    createPullRequest: (body) => request('/pulls', { method: 'POST', body: JSON.stringify(body) }),
    dispatchWorkflow: ({ workflow, ref, inputs }) => request(`/actions/workflows/${workflow}/dispatches`, {
      method: 'POST', body: JSON.stringify({ ref, inputs }),
    }),
    async listWorkflowRuns({ workflow, event, branch, createdAfter }) {
      const query = new URLSearchParams({ event, branch, created: `>=${createdAfter}`, per_page: '100' })
      const response = await request(`/actions/workflows/${workflow}/runs?${query}`)
      if (Number.isSafeInteger(response.total_count) && response.total_count > (response.workflow_runs?.length ?? 0)) {
        fail('duplicate_promotion', 'The workflow run list is incomplete; concurrent proof evidence is ambiguous.')
      }
      return response.workflow_runs ?? []
    },
    async getWorkflowRunJobs(id) {
      const response = await request(`/actions/runs/${id}/jobs?per_page=100`)
      if (Number.isSafeInteger(response.total_count) && response.total_count > (response.jobs?.length ?? 0)) {
        fail('proof_missing', 'The CI job list is incomplete.')
      }
      return response.jobs ?? []
    },
    getWorkflowRun: (id) => request(`/actions/runs/${id}`),
    async getCheckRun(url) {
      if (typeof url !== 'string' || !url.startsWith(`${root}/`)) throw new Error('Unexpected check-run URL.')
      return request(url.slice(root.length))
    },
    async mergePullRequest(number, { sha, method }) {
      return request(`/pulls/${number}/merge`, { method: 'PUT', body: JSON.stringify({ sha, merge_method: method }) })
    },
  }
}

async function main() {
  const repository = process.env.GITHUB_REPOSITORY
  const eventPath = process.env.GITHUB_EVENT_PATH
  const token = process.env.GITHUB_TOKEN
  if (!repository || !eventPath || !token) throw new Error('Promotion requires GITHUB_REPOSITORY, GITHUB_EVENT_PATH and GITHUB_TOKEN.')
  validateHelperRef(process.env.PROMOTION_HELPER_REF)
  const payload = JSON.parse(await readFile(eventPath, 'utf8'))
  const config = {
    experimentalBranch: 'experimental',
    defaultBranch: 'main',
    ciWorkflow: { file: 'ci.yml', path: '.github/workflows/ci.yml' },
    gateJobName: 'Promotion gate',
    promotionProofPrefix: 'promotion proof',
    requiredJobNames: [
      'Promotion gate', 'Format and Clippy (Windows)', 'Workspace tests (Windows)',
      'Example tests (desktop-2d)', 'Example tests (first-project)',
      'Example tests (native-extension)', 'Example tests (programmable-world)',
      'Example tests (moving-entity)', 'Test count gate', 'Workspace check (Linux)',
      'Workspace tests (Linux)', 'AppImage (Linux)', 'Workspace tests (macOS)',
      'App bundle (macOS)', 'Portable library compile (WebAssembly)', 'Supply chain (cargo-deny)',
    ],
  }
  const github = apiClient({ repository, token, apiUrl: process.env.GITHUB_API_URL ?? 'https://api.github.com', config })
  let event
  if (process.env.GITHUB_EVENT_NAME === 'workflow_run') {
    const run = payload.workflow_run
    if (payload.action !== 'completed' || run?.name !== 'Experimental merge observer' ||
        run.event !== 'pull_request' || run.head_branch !== config.experimentalBranch ||
        run.conclusion !== 'success' || !sameRepository(run.head_repository?.full_name, repository) || !isSha(run.head_sha)) {
      fail('invalid_event', 'Trusted writer requires a successful same-repository experimental merge observer run.')
    }
    const prs = await github.getPullRequestsForCommit(run.head_sha)
    if (prs.length >= 100) fail('invalid_event', 'Source PR lookup may be incomplete; refusing ambiguous event identity.')
    const sources = prs.filter((pr) => pr.state === 'closed' && !!pr.merged_at &&
      pr.base?.ref === config.experimentalBranch &&
      sameRepository(pr.base?.repo?.full_name, repository) && sameRepository(pr.head?.repo?.full_name, repository) &&
      (pr.merge_commit_sha === run.head_sha || pr.head?.sha === run.head_sha))
    if (sources.length !== 1) fail('invalid_event', `Expected one live merged source PR for observer SHA; found ${sources.length}.`)
    event = { eventName: 'pull_request', action: 'closed', repository: payload.repository,
      pull_request: { ...sources[0], merged: true } }
  } else {
    event = {
      eventName: process.env.GITHUB_EVENT_NAME,
      action: payload.action,
      repository: payload.repository,
      pull_request: payload.pull_request,
    }
  }
  const deps = {
    repository,
    config,
    github,
    now: () => Date.now(),
    sleep: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
  }
  const stage = process.env.PROMOTION_STAGE
  let output
  if (stage === 'prepare') {
    output = await preparePromotion(event, deps)
    await writeOutputs({
      status: output.status,
      promotion_pr: output.pr,
      promotion_head: output.head,
      promotion_base: output.base,
      promotion_tree: output.tree,
      promotion_merge_sha: output.mergeSha,
    })
  } else if (stage === 'dispatch') {
    const prepared = preparedFromEnvironment()
    const proofRun = await dispatchPromotion(prepared, deps)
    output = { status: 'proved', runId: proofRun.id }
    await writeOutputs({ proof_run_id: proofRun.id, dispatch_time: proofRun.dispatchTime })
  } else if (stage === 'merge') {
    output = await mergePromotion(preparedFromEnvironment(), Number(process.env.PROMOTION_PROOF_RUN_ID),
      Number(process.env.PROMOTION_DISPATCH_TIME), deps)
  } else {
    fail('invalid_stage', 'Promotion requires a prepare, dispatch, or merge stage.')
  }
  console.info(JSON.stringify(output))
}

function preparedFromEnvironment() {
  const prepared = {
    status: 'ready', pr: Number(process.env.PROMOTION_PR), head: process.env.PROMOTION_HEAD,
    base: process.env.PROMOTION_BASE, tree: process.env.PROMOTION_TREE,
    mergeSha: process.env.PROMOTION_MERGE_SHA,
  }
  if (!Number.isSafeInteger(prepared.pr) || prepared.pr < 1 || !isSha(prepared.head) ||
      !isSha(prepared.base) || !isSha(prepared.tree) || !isSha(prepared.mergeSha)) {
    fail('invalid_input', 'Promotion stage inputs are incomplete or invalid.')
  }
  return prepared
}

async function writeOutputs(values) {
  if (!process.env.GITHUB_OUTPUT) return
  const lines = Object.entries(values).map(([key, value]) => `${key}=${value ?? ''}`).join('\n')
  await appendFile(process.env.GITHUB_OUTPUT, `${lines}\n`, 'utf8')
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  main().catch((error) => {
    console.error(`${error.code ?? 'promotion_error'}: ${error.message}`)
    process.exitCode = 1
  })
}
