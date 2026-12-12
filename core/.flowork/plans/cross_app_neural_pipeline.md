# Flowork OS Cross-App Neural Pipeline Implementation Plan

## Objective
Transform `flowork-pipe` and `flowork-neural-bus` from a passive broadcast skeleton into an active, closed-loop cross-app execution engine. Output from stage $N$ (e.g., generated media, output JSON, file paths) will dynamically feed as input into stage $N+1$, supporting both live WebSocket-connected apps and headless CLI fallback.

## Key Files & Context
- `/opt/floworkos/bin/flowork-neural-bus.js`: Node.js Neural Bus daemon serving UNIX domain socket and HTTP port 18095. Currently `executePipeline()` blind-broadcasts events without collecting results or feeding payload forward.
- `/opt/floworkos/bin/flowork-pipe`: Python CLI parser translating pipe expressions (e.g., `app1::action --arg val | app2::action`) into pipeline payloads sent to `/api/bus/pipe`.
- `/opt/floworkos/connector/neural_bus_sdk.py`: Python SDK used by apps and workers to interact with the Neural Bus.

## Implementation Steps

### 1. Upgrade `flowork-neural-bus.js` Pipeline Engine
- Implement a sequential execution loop in `executePipeline(pipeline, initialPayload)`.
- For each stage:
  1. Check if the target `app` has an active connected client (WebSocket or IPC socket). If connected, dispatch the action and await the response with a timeout.
  2. If the app is NOT connected, activate **Headless CLI Fallback**:
     - Check `/opt/floworkos/apps/<app>/bin/<app>-cli` or `/opt/floworkos/bin/<app>`.
     - Execute the action headlessly via `child_process.spawnSync` with JSON/CLI flags, passing `currentPayload` as stdin or argument.
  3. Extract output (e.g., generated file path, text output, metadata) and merge into `currentPayload` for the next stage.
  4. If a stage fails, halt the pipeline and return `{ status: "error", failed_stage: i, error: err }`.
- Return final execution state and outputs in the HTTP response to `flowork-pipe`.

### 2. Enhance `flowork-pipe` CLI Orchestrator
- Update `execute_pipeline()` to print progressive status for each completed stage (duration, output summary).
- Handle parameter substitution: allow referencing `{input}`, `{file}`, or `{prev}` in pipeline stage arguments.
- Return Exit Code 0 on complete pipeline success, or Exit Code 1 with actionable diagnostics on failure.

### 3. Verify & Test End-to-End Execution
- Build an automated verification script that executes a 2-stage and 3-stage pipeline (e.g. synthesis/sound processing -> flowfs indexing / inspection).
- Confirm empirical Exit Code 0 and data propagation.
