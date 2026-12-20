import { useEffect, useState } from "react"
import { z } from "zod"
import { ArrowLeft, ExternalLink, ChevronDown } from "lucide-react"
import { useGitHub, bytes } from "./github"
import { Busy, Fault, Status } from "./common"
import { demoPR } from "./demo"
import { message, type Route } from "./types"
const status = z.object({
  id: z.number().int().positive(),
  name: z.string(),
  status: z.string(),
  conclusion: z.string().nullish(),
})
const job = status.extend({
  run_id: z.number(),
  run_attempt: z.number().optional(),
  steps: z.array(status.omit({ id: true })).optional(),
})
const run = status.extend({ run_attempt: z.number().int().positive(), display_title: z.string() })
type Job = z.infer<typeof job>
type Run = z.infer<typeof run>
const done = { status: "completed", conclusion: "success" }
const examples = [{ id: 901, name: "CI", display_title: demoPR.title, run_attempt: 1, ...done }]
const exampleJobs = demoPR.checks!.map((c) => ({
  id: c.job!,
  name: c.name,
  run_id: 901,
  run_attempt: 1,
  ...done,
  steps: ["Checkout", "Install Rust", "Run " + c.name].map((name) => ({ name, ...done })),
}))
export function CI({
  route,
  go,
  select,
}: {
  route: Route
  go: (r: Route) => void
  select: (r: Route) => void
}) {
  const { get } = useGitHub()
  // Only direct navigation loads a new run list. Selecting a run or job
  // within it should not lose the other rows or fetch them again.
  const [entry] = useState(route)
  const [runs, set] = useState<Run[]>(),
    [selected, pick] = useState<Run>(),
    [jobs, load] = useState<Job[]>(),
    [current, view] = useState<Job>(),
    [error, fail] = useState(""),
    [problem, notify] = useState("")
  const demo = route.origin === "demo"
  useEffect(() => {
    const c = new AbortController()
    async function start() {
      let attempt = entry.attempt
      if (!demo && entry.job) {
        const target = job.parse(await get(entry.repo, "actions/jobs/" + entry.job, c.signal))
        if (target.id !== entry.job || target.run_id !== entry.run)
          throw Error("Requested job does not belong to this run.")
        attempt = target.run_attempt
      }
      const values = demo
        ? examples
        : entry.run
          ? [
              run.parse(
                await get(
                  entry.repo,
                  "actions/runs/" + entry.run + (attempt ? "/attempts/" + attempt : ""),
                  c.signal,
                ),
              ),
            ]
          : z.array(run).parse((await get(entry.repo, "actions/runs?per_page=25", c.signal)).workflow_runs)
      if (entry.run && (values[0]?.id !== entry.run || (attempt && values[0].run_attempt !== attempt)))
        throw Error("Requested run or attempt not found.")
      if (!c.signal.aborted) {
        set(values)
        pick(values[0])
      }
    }
    start().catch((e) => {
      if (!c.signal.aborted) fail(message(e))
    })
    return () => c.abort()
  }, [entry, demo, get])
  useEffect(() => {
    if (!selected) return
    const c = new AbortController()
    notify("")
    load(undefined)
    view(undefined)
    async function start() {
      const values = demo
        ? exampleJobs
        : z
            .array(job)
            .parse(
              (
                await get(
                  entry.repo,
                  "actions/runs/" +
                    selected!.id +
                    "/attempts/" +
                    selected!.run_attempt +
                    "/jobs?per_page=100",
                  c.signal,
                )
              ).jobs,
            )
      if (c.signal.aborted) return
      const valid = values.filter(
        (j) => j.run_id === selected!.id && (!j.run_attempt || j.run_attempt === selected!.run_attempt),
      )
      load(valid)
      const target = entry.job ? valid.find((j) => j.id === entry.job) : valid[0]
      if (entry.job && !target) notify("Requested job not present in this attempt. No substitute selected.")
      view(target)
    }
    start().catch((e) => {
      if (!c.signal.aborted) notify(message(e))
    })
    return () => c.abort()
  }, [selected, entry, demo, get])
  return (
    <div className="browse">
      <aside>
        <div className="row">
          <h2>Actions</h2>
          {route.pr && (
            <button
              className="bordered push"
              onClick={() => go({ origin: route.origin, repo: route.repo, view: "pr", pr: route.pr })}
            >
              <ArrowLeft />
              PR #{route.pr}
            </button>
          )}
        </div>
        {error ? (
          <Fault error={error} />
        ) : !runs ? (
          <Busy text="Reading workflow runs…" />
        ) : !runs.length ? (
          <p>No runs found.</p>
        ) : (
          runs.map((r) => (
            <div key={r.id}>
              <button
                className="item"
                aria-current={r === selected}
                onClick={() => {
                  if (r === selected && route.run && !route.job) return
                  pick(r)
                  const attempt = route.job && r === selected ? r.run_attempt : undefined
                  select({ ...route, run: r.id, job: undefined, attempt })
                }}
              >
                <Status value={r.conclusion ?? r.status} />
                <div>
                  {r.display_title}
                  <small>
                    {r.name} · attempt {r.run_attempt}
                  </small>
                </div>
                <ChevronDown className={r === selected ? "push" : "right push"} />
              </button>
              {r === selected && (
                <div className="jobs">
                  {problem && <Fault error={problem} />}
                  {!jobs && !problem && <Busy text="Reading jobs…" />}
                  {jobs?.map((j) => (
                    <button
                      key={j.id}
                      className="listOption"
                      aria-current={j === current}
                      onClick={() => {
                        view(j)
                        notify("")
                        select({ ...route, run: r.id, job: j.id, attempt: undefined })
                      }}
                    >
                      <Status value={j.conclusion ?? j.status} />
                      {j.name}
                    </button>
                  ))}
                  {jobs?.length === 0 && <p>No jobs reported.</p>}
                  {jobs?.length === 100 && <small>First 100 jobs</small>}
                </div>
              )}
            </div>
          ))
        )}
        {runs?.length === 25 && <small>Latest 25 runs</small>}
      </aside>
      <article>
        {current ? (
          <Output key={current.id} job={current} route={route} />
        ) : (
          <p>Select a job to see its steps and available output.</p>
        )}
      </article>
    </div>
  )
}
function Output({ job, route }: { job: Job; route: Route }) {
  const { response } = useGitHub()
  const [text, set] = useState(""),
    [notice, say] = useState("Reading job log…")
  useEffect(() => {
    if (route.origin === "demo") {
      set(
        "00:00  Checking out orbit-labs/relay\n00:02  Installing Rust toolchain\n00:05  Running " +
          job.name +
          "\n00:12  Process completed with exit code 0",
      )
      say("End of example log")
      return
    }
    const ctrl = new AbortController()
    async function read() {
      const res = await response(route.repo, "actions/jobs/" + job.id + "/logs", ctrl.signal)
      const result = await bytes(res, 2097152, set)
      set(result)
      say("End of job log")
    }
    read().catch((e) => {
      if (!ctrl.signal.aborted) say(message(e) + " Full logs may require sign-in on GitHub.")
    })
    return () => ctrl.abort()
  }, [job, route.repo, route.origin, response])
  return (
    <>
      <h1>{job.name}</h1>
      <h3>Steps</h3>
      {job.steps?.map((s, i) => (
        <div className="step row" key={i}>
          <Status value={s.conclusion ?? s.status} />
          {s.name}
          <span className="muted push">{s.conclusion ?? s.status}</span>
        </div>
      ))}
      {!job.steps?.length && <p>No step details available.</p>}
      <h3>Job log</h3>
      {text && <pre className="plain">{text}</pre>}
      <p className="muted">{notice}</p>
      {route.origin === "github" && (
        <a
          target="_blank"
          rel="noreferrer"
          href={"https://github.com/" + route.repo + "/actions/runs/" + job.run_id + "/job/" + job.id}
        >
          Open job on GitHub <ExternalLink />
        </a>
      )}
    </>
  )
}
