# Friction log: CopilotKit OpenBot as an A2UI host and enterprise agent harness

- **Date:** 2026-12-11
- **Subject:** [CopilotKit/OpenBot](https://github.com/CopilotKit/OpenBot) at commit `1a953ee` (package version 1.2.17, backend images pinned to `v1.2.17` in `backend-images.env`)
- **Environment:** Linux cloud container, Bun 1.4.4, Node 22, Docker 29, no model API key, outbound network limited to package registries and GitHub
- **Questions:**
    1. Does it run, and what breaks along the way?
    2. How much A2UI does it use, which protocol version, and which catalog?
    3. If a company wants to make its existing enterprise application agent-first and use OpenBot as the harness, what does it have to build?

## Summary

- **OpenBot is mostly an open client around a closed server.** The MIT repository holds the web, desktop and mobile front ends, the agent harnesses (`agent-*`), the API specification and the docs. The API server is not in the repository: it ships only as the `ghcr.io/copilotkit/openbot` image (`docker-compose.yml:120-171`). That server holds the gateway, Cedar policy, audit, the MCP client, tool classification and the A2UI `render_ui` tool. It refuses to start without CopilotKit Intelligence, a separately licensed service that needs a CopilotKit account (`README.md:498-514`).
- **The full stack couldn't run here.** The server image wouldn't pull (its blobs are served from a host this sandbox blocks), the CopilotKit and model-provider hosts were blocked, and no model key was available. Everything that runs without the server did run:
    - the business-intelligence eval, which uses a scripted model, a real MCP data app and CopilotKit's real A2UI middleware: 6 of 6 pass;
    - the A2UI browser tests in real Chromium: 11 of 12 pass;
    - the unit test suite: see [Test results](#test-results).
- **The A2UI usage is substantial.** OpenBot emits and renders A2UI **v1.0** only. Agents draw by calling a `render_ui` tool, and results stream back as AG-UI activities. The renderer is CopilotKit's `@copilotkit/a2ui-renderer` (which uses `@a2ui/web_core@0.15.0`). The A2UI-specific front-end code is about 3,100 lines, with 4,664 lines of tests.
- **The catalog is not the A2UI basic catalog.** OpenBot advertises `openbot/ui@1`, which extends `copilotkit/standard@1`: 69 components, including all 18 basic-catalog names. The shared names have different props, though. I ran all 43 basic-catalog v1 examples from this repository through CopilotKit's validator with OpenBot's catalog:
    - as written, **0 of 43** are accepted, because the basic catalog id is unknown;
    - with `catalogId` removed, 3 of 43 are accepted. The rest fail on `Text.variant` (36 examples) and `Button.action` (4 examples).

    An agent built against A2UI's own basic catalog won't draw anything in OpenBot without being rewritten.

- **For an enterprise application, the work is mostly one MCP server.** Most of what's left is identity plumbing: getting the signed-in person's identity to your API. The section [What an enterprise has to build](#what-an-enterprise-has-to-build) lists the pieces.

## 1. Running it

Each step below records what I did and what happened.

| #   | Step                                                                                | Result                                                                                                                                                                                          | Friction                                                                                                                                                                                                                                                                                                                                                                                                 |
| --- | ----------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Find the project. "open.bot by CopilotKit"                                          | Repository `CopilotKit/OpenBot`, 15k stars                                                                                                                                                      | Low. The product, the site and the repository use three names: OpenBot, open.bot and "AI coworkers".                                                                                                                                                                                                                                                                                                     |
| 2   | Read the README                                                                     | 59 KB README, a 1.18 MB `CHANGELOG.md`, and a 30 KB `prompt.txt` "to paste into your AI assistant"                                                                                              | Medium. Requirements are spread across the README, `prompt.txt` and `docs/configuration.md`. The licensing table explains the Intelligence dependency, but only after the download buttons.                                                                                                                                                                                                              |
| 3   | `bun install`                                                                       | 1,292 packages in 4.7 s                                                                                                                                                                         | None                                                                                                                                                                                                                                                                                                                                                                                                     |
| 4   | Read the requirements for `scripts/start.sh`                                        | Docker, Bun 1.4+, **a CopilotKit account** and a model key                                                                                                                                      | High. The server won't start without `INTELLIGENCE_API_URL`, `INTELLIGENCE_GATEWAY_WS_URL` and `CPK_INTELLIGENCE_API_KEY`. The local Intelligence is "a preview for macOS with Docker Desktop" (`README.md:230`, `README.md:331`), so on Linux the only option is the managed service, which needs a browser sign-in (`npx copilotkit login`). There is no offline or mock Intelligence for development. |
| 5   | Start Docker                                                                        | `dockerd` was not running in the container and had to be started by hand                                                                                                                        | Environment-specific, not OpenBot's fault                                                                                                                                                                                                                                                                                                                                                                |
| 6   | `docker pull ghcr.io/copilotkit/openbot:v1.2.17`                                    | Failed. ghcr.io answers, but the layer blobs come from `pkg-containers.githubusercontent.com`, which the sandbox blocks.                                                                        | Environment-specific. Anyone behind an egress allowlist will hit this, and the README names only `ghcr.io`.                                                                                                                                                                                                                                                                                              |
| 7   | Look for a way to build the server from source                                      | None. No server source and no Dockerfile for it. `CONTRIBUTING.md:13-25` says server changes are made by maintainers in another repository.                                                     | **High.** "Open, self-hostable alternative" (the GitHub description), but the part that enforces policy can't be read, patched or built.                                                                                                                                                                                                                                                                 |
| 8   | Find something that runs without the server                                         | `examples/business-intelligence/eval` runs a Bot over plain AG-UI with a scripted model (`@copilotkit/aimock`), a real MCP data app over SQLite, and CopilotKit's real `GenerativeUIMiddleware` | Good. This is the best way in for a developer, but nothing in the README mentions it.                                                                                                                                                                                                                                                                                                                    |
| 9   | `bun test examples/business-intelligence/eval/eval.test.ts`                         | 4 pass, **2 skip**                                                                                                                                                                              | Medium. The skips are silent: the summary doesn't say why. One needs `npm ci` in `agent-langgraph-ts/` (`eval/agents.ts:50-61`), the other `uv`.                                                                                                                                                                                                                                                         |
| 10  | `npm ci` in `agent-langgraph-ts`, rerun                                             | **6 of 6 pass**                                                                                                                                                                                 | One workspace uses npm while the rest of the repository uses Bun                                                                                                                                                                                                                                                                                                                                         |
| 11  | `bun test app/tests/a2ui*`                                                          | 24 pass, 27 skip                                                                                                                                                                                | Medium. The browser tests skip unless `OPENBOT_APP_BROWSER=1`, again with no reason printed.                                                                                                                                                                                                                                                                                                             |
| 12  | Run the browser tests with the preinstalled Chromium                                | `Executable doesn't exist at .../chromium-1234`                                                                                                                                                 | Low. `playwright-core` is pinned to 1.62.1 and launches by channel, so there is no way to pass an executable path. I worked around it by symlinking the installed build under the expected name.                                                                                                                                                                                                         |
| 13  | `OPENBOT_APP_BROWSER=1 OPENBOT_APP_SHOTS=… bun test app/tests/a2ui-canvas.test.tsx` | **11 pass, 1 fail**. Screenshots saved.                                                                                                                                                         | See issue A-6: at phone width the panel turns into a sheet whose close button is labelled "Close", not "Close details". The screenshot tests are opt-in, so CI never runs them.                                                                                                                                                                                                                          |
| 14  | `bun run test` (full suite)                                                         | See [Test results](#test-results)                                                                                                                                                               | The suite needs `helm`, `pg_dump`, Docker Compose and the release-signing tools on `PATH`, and it fails rather than skips without them                                                                                                                                                                                                                                                                   |

### What the A2UI canvas looks like

The browser tests drive OpenBot's real conversation view and canvas, with a stock AG-UI agent playing scripted turns. In the rendered screenshots, a Business Intelligence answer puts a canvas card in the transcript and opens a side panel with a `Title`, a `SourceNote`, a grouped bar `Chart` and a `Table`. When one component is rejected, the rest of the surface still draws, and an inline notice says "One part of this answer couldn't be shown. The Bot is told what went wrong and can fix it." That partial-failure handling comes from `app/src/lib/copilot/surface-lifecycle.ts:38-50`, which splits a `createSurface` with inline components into one `updateComponents` per component.

![OpenBot canvas showing a Business Intelligence answer drawn with A2UI](openbot-assets/a2ui-canvas.png)

![The same answer with one rejected component and the inline notice](openbot-assets/a2ui-canvas-rejected-part.png)

## 2. How much A2UI OpenBot uses

### Protocol version

v1.0 only:

- CopilotKit's validator rejects any operation without `"version": "1.0"`.
- It rejects v0.9 `{"path": …}` bindings and asks for `{"@path": …}`. That matches `specification/v1_0/json/common_types.json`.
- Surfaces drawn with v0.9 before OpenBot 0.3.0 no longer render (`CHANGELOG.md:8628`).

### Packages

All of these come in transitively; OpenBot depends directly only on `@copilotkit/react-core@1.92.0` and `@copilotkit/runtime@1.92.0`.

| Package                     | Version | Role                                                               |
| --------------------------- | ------- | ------------------------------------------------------------------ |
| `@copilotkit/a2ui-renderer` | 1.92.0  | React renderer                                                     |
| `@a2ui/web_core`            | 0.15.0  | A2UI state model, under the renderer                               |
| `@ag-ui/a2ui-middleware`    | 0.0.16  | AG-UI to A2UI bridge                                               |
| `@ag-ui/a2ui-toolkit`       | 0.0.5   | AG-UI to A2UI bridge                                               |
| `a2ui-agent-sdk`            | 0.10.0  | Python, pulled in by `ag-ui-adk` in `agent-adk` and never imported |
| `a2ui-core`                 | 0.5.0   | Python, pulled in by `ag-ui-adk` in `agent-adk` and never imported |

### How an agent draws

1. The CopilotKit runtime adds two tools to every run: `render_ui`, with `{target: "chat" | "canvas", operations: [A2UI messages]}`, and `read_ui_guide`.
2. The browser advertises its catalog in `forwardedProps.copilotkit.ui["1.0"]` as `supportedCatalogIds` plus an `inlineCatalogs` entry. That has the shape of the v1.0 `renderer_capabilities.json`.
3. OpenBot adds `NATIVE_UI_GUIDANCE` (`app/src/lib/copilot/a2ui-guidance.ts`) to every run's context.
4. The runtime validates each operation against the catalog and returns per-part rejections to the model. Accepted operations stream to the client as AG-UI `generative-ui-surface` activities.
5. A button click sends a v1.0 `action` envelope in `forwardedProps` and starts a **new** agent run. If a run is already active, the click fails with `agent_busy`.

Every agent harness gets `render_ui` the same way: LangGraph TS, ADK, Strands, CrewAI and the rest. A remote AG-UI agent gets it too, so a BYO agent can draw without knowing any A2UI library.

### Catalog

OpenBot advertises `openbot/ui@1`, built with `createGenerativeUI` in `app/src/lib/copilot/a2ui.ts:101-152`:

- **Base:** CopilotKit's `copilotkit/standard@1` (65 components) minus `Map`, `Favicon`, `LinkCard` and `Citation`.
- **OpenBot's own components:** `Breakdown`, `KpiCard`, `FilterBar` and `SourceNote` (`a2ui-bi.tsx`, `a2ui-breakdown.tsx`).
- **Overrides:** OpenBot redeclares `Card` and `Chart`, and supplies its own React components for `Code`, `Markdown`, `Table`, `TableCell` and `TextField`.
- **Functions:** the 14 standard functions plus CopilotKit's own `calc` and `series`. The guidance prompt relies on `calc`.
- **Total:** 69 components in the captured inline catalog.

Compared with the A2UI basic catalog (`catalogs/basic/v1/catalog.json`, 18 components):

|                        | A2UI basic v1                                                     | OpenBot (`openbot/ui@1`)                                                                                              |
| ---------------------- | ----------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| Catalog id             | `https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json` | `openbot/ui@1`, `copilotkit/standard@1`. The basic id is not accepted.                                                |
| Text style             | `variant: h1…caption`                                             | `size`, `strong`, `fontWeight`, `color`; `Title` and `Caption` are separate components                                |
| Button action          | `action`                                                          | `onClick` event, plus `child`/`children` slots                                                                        |
| Unknown props          | Schema-dependent                                                  | Rejected: `unknown prop "x"`                                                                                          |
| Catalog as a JSON file | Yes                                                               | No. It exists only as zod schemas in CopilotKit and the `openbot/ui@1` code, and `exportA2UICatalog` is never called. |

**Measured interoperability.** I captured OpenBot's advertised catalog from its own provider (the eval's `BI_EVAL_CAPTURE_TO` hook). I then ran every example in `catalogs/basic/v1/examples/` through `validateOperation` from `@copilotkit/shared@1.92.0`, which is the check the runtime applies before anything renders. The probe script is in [the appendix](#appendix-reproducing-the-catalog-check).

```text
== as written: 0 accepted, 43 rejected
 43  unknown catalog "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json";
     leave out catalogId or use one of: "openbot/ui@1", "copilotkit/standard@1"

== catalogId removed: 3 accepted, 40 rejected
 36  component "…": unknown prop "variant"   e.g. 00_complex-layout.json
  4  component "…": unknown prop "action"    e.g. 00_incremental.json
```

The validator stops at the first problem in each message, so these counts are a floor on the incompatibilities.

### Other generative-UI paths in OpenBot

A2UI is one of four ways a Bot can show something other than text:

| Path                  | What it is                                                                                                                      | Extensible without a fork?                   |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------- |
| A2UI `render_ui`      | Composed from the catalog above. The prompts make it the default for quick interactive answers and canvas analyses.             | No new components without rebuilding the app |
| Compiled gallery      | 12 files in `app/src/components/gallery/`, about 15 front-end tools (`askApproval`, `askForm`, `showTable`, …), granted per Bot | No                                           |
| Playground components | HTML, CSS and JS written in `/admin/playground`, run in a sandboxed frame                                                       | Yes, published at runtime                    |
| Artifacts             | Documents, slides and dashboards. They can't contain A2UI (`shared/bot-prompt.ts:464`).                                         | n/a                                          |

## 3. What an enterprise has to build

The scenario is a B2B SaaS application with a REST API, its own OIDC sign-in, multi-tenant data, role-based permissions and a React web UI. OpenBot supplies the harness: chat surfaces, Bots, approvals, audit, routines, memory and per-person computers. The company supplies the connector.

### The minimum

1. **An MCP server over your API.** This is the connector. Register it at Admin → Apps → Add custom MCP, or with the API (`replaceApp`, `api/openapi/apps.yaml:1266-1440`). Requirements:
    - **Public HTTPS.** Private addresses, IP literals, internal suffixes and redirects are refused (`docs/plugins/mcp-by-url.md:99-105`, `api/openapi/apps.yaml:1287`). Unlike agent endpoints, MCP servers have no private-host allowlist; `OPENBOT_ALLOW_LOOPBACK_MCP=1` is for development only. An internal-only API therefore needs a public front door, or the work has to go through a BYO agent instead.
    - **Annotate every tool.** OpenBot counts a tool as a read only if it has `readOnlyHint` and no `destructiveHint` (`CHANGELOG.md:5996-6001`). Anything else is a write. Approval cards otherwise depend on verbs in the tool name (`delete`, `send`, `share`, `post`, `pay`; `docs/approvals.md:46-56`), so `approve_invoice` or `set_role` won't ask unless it carries `destructiveHint` or a Cedar rule covers it.
    - **Stay under 50 tools per Bot, or plan for `search_tools`.** Above 50, a Bot's tools are hidden behind a search step (`docs/architecture.md:429-437`).
    - **Enforce tenant and role scoping yourself, on every call.** OpenBot decides whether a Bot may call a tool. It doesn't know which rows a person may see.
2. **Per-user identity on MCP calls.** Choose one of these:
    - **`hostToken` (RFC 7523).** OpenBot signs a short ES256 assertion about the person (`sub`, `org`, `aud`; 60-second `jti`) and posts a `jwt-bearer` grant to _your_ token endpoint. It then sends the access token you return as `Authorization: Bearer` on every MCP call. You build the token endpoint and trust OpenBot's JWKS at `/.well-known/jwks.json` (`docs/configuration.md:981-1150`). The person must have signed in through **embedded sign-in**, and **an organization that requires single sign-on refuses `hostToken`** (`docs/configuration.md:1150`).
    - **Per-user MCP OAuth.** Your MCP server is an OAuth resource server with RFC 9728 metadata, plus dynamic client registration (RFC 7591) or a client-ID metadata document. Each person consents once (`docs/plugins/mcp-by-url.md:44-90`).
    - **`entraScope`.** Entra on-behalf-of, for Microsoft sign-in only.
    - **A shared key.** Admin-only, with no per-user scoping. Avoid it for tenant data.

    There is no generic OIDC token exchange (Okta, for example), and OpenBot never forwards the person's own session token.

3. **Sign-in.** Configure Google, Microsoft, Okta or Apple in the environment, or register a SAML or OIDC provider at runtime (Admin → Identity providers), routed by email domain. SCIM is at `/api/auth/scim/v2`.
4. **Grants and policy.** Grant the app's tools per Bot (`/bots/{id}/grants`). Write Cedar rules on `context.mcp.server`, `.tool` and `.effect` in `/admin/boundaries`.

### Optional pieces, by goal

| Goal                                  | Build                                                                                                                                                         | Notes                                                                                                                                                                                                                                                                  |
| ------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Bots defined in code                  | A tenant package (`TENANT_PACKAGE_DIR`): `brand.yaml`, `agents.yaml`, `channels.yaml`, `model.yaml`, `knowledge.yaml`, optional `skills.yaml` and `theme.css` | The package can't grant tools. `channels.yaml` `allowed_groups` is stored but not enforced, and `knowledge.yaml` is validated but never read (`docs/configuration.md:1953-1999`). Nothing documents how to mount a package into the published image or the Helm chart. |
| Keep your own agent                   | An AG-UI endpoint, registered at `/bots`, with a write-only auth header. Private hosts must be in `AGENT_ENDPOINT_ALLOWED_HOSTS`.                             | Each run carries `standing-role:<id>` and `granted-tools:<id>` system messages, plus an **unsigned** name and email. Use OpenBot's granted MCP tools for anything per-user; the agent's own tools skip OpenBot's approvals.                                            |
| Show records in your app's look       | Playground components (no deploy), or fork the app for compiled gallery components or new A2UI catalog components                                             | Data functions are fixed to what the server ships (`botActivity`, `recentRefusals`)                                                                                                                                                                                    |
| OpenBot inside your web app           | Embedded sign-in (`OPENBOT_EMBED_ISSUER`, `_JWKS_URL`, `_AUDIENCE`, `_ORIGINS`) and `configureEmbed()` (`app/src/lib/embed/config.ts`)                        | Embeds the whole single-page app; there is no chat-only widget. The `extension/` browser extension is deprecated as of 2026-12-08.                                                                                                                                     |
| Your app's events start Bot work      | A goal trigger (`createGoalTrigger`, `api/openapi/schedules.yaml:1813`) with a generic webhook                                                                | The webhook signature scheme isn't documented, and `/api/events` isn't in the OpenAPI spec. Limits: 30 events per hour and 720 per day per person.                                                                                                                     |
| Slack or Teams                        | OpenTag, a separate open-source front end that calls OpenBot as its AG-UI agent                                                                               | Each person links with a one-time code                                                                                                                                                                                                                                 |
| Your own UI renders A2UI from OpenBot | Target `openbot/ui@1` / `copilotkit/standard@1` props, not the A2UI basic catalog                                                                             | See the catalog check above                                                                                                                                                                                                                                            |

### Effort, roughly

| Piece                                                        | Size                                            | Note                                                                                                                                                   |
| ------------------------------------------------------------ | ----------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| MCP server over an existing REST API                         | 1–3 weeks                                       | Depends on how many tools you expose and how carefully you annotate them                                                                               |
| `hostToken` token endpoint, JWKS trust, and embedded sign-in | 1–2 weeks                                       | Only if the UI is embedded. Otherwise per-user MCP OAuth, which is about the same work if your authorization server lacks dynamic client registration. |
| Bots, skills and Cedar rules                                 | Days                                            | Configuration rather than code                                                                                                                         |
| Licensing and procurement for CopilotKit Intelligence        | Not engineering, but it is on the critical path |                                                                                                                                                        |

## 4. Issues

Severity: **High** blocks or changes the decision; **Med** costs hours or causes wrong behaviour; **Low** is polish.

### Architecture and licensing

| ID  | Sev  | Issue                                                                                                                                                                                     | Evidence                                              |
| --- | ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------- |
| L-1 | High | The API server is image-only. You can't audit or extend policy enforcement, tool classification, the MCP URL checks or the `render_ui` validation.                                        | `docker-compose.yml:120-171`, `CONTRIBUTING.md:13-25` |
| L-2 | High | The server won't start without CopilotKit Intelligence. The local install is a macOS-only preview, so on Linux you must sign in to the managed service. There is no mock for development. | `README.md:230,331`, `README.md:498-514`              |
| L-3 | Med  | The Helm charts install a CopilotKit management agent **on by default**. It sends a heartbeat every minute and can restart workloads on commands CopilotKit signs.                        | `README.md:180-184`                                   |
| L-4 | Low  | The architecture diagram lists lanes (HashiCorp Vault, AWS Secrets Manager, Daytona, E2B, Modal) that appear nowhere else: no docs and no configuration.                                  | `README.md:94` (image alt text)                       |

### A2UI

| ID  | Sev  | Issue                                                                                                                                                                                                                                                                                                                                                              | Evidence                                                                                                   |
| --- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------- |
| A-1 | High | The A2UI basic catalog id isn't accepted, and the shared component names (`Text`, `Button`, `Card`, …) take different props. 0 of 43 basic examples validate; 3 of 43 do without `catalogId`.                                                                                                                                                                      | Probe output above                                                                                         |
| A-2 | Med  | No catalog JSON is published. Agents and third-party renderers can learn the catalog only from the `inlineCatalogs` the browser sends at run time.                                                                                                                                                                                                                 | `app/src/lib/copilot/a2ui.ts:101-152`                                                                      |
| A-3 | Med  | The prompts rely on CopilotKit-only functions (`calc`, `series`) and CopilotKit-specific `events`, `slots` and `writable` declarations.                                                                                                                                                                                                                            | `a2ui-guidance.ts:43`                                                                                      |
| A-4 | Med  | Each A2UI action starts a new agent run, and a click during an active run fails with `agent_busy`.                                                                                                                                                                                                                                                                 | `use-generative-ui-root-*.mjs:240-262` in `@copilotkit/react-core`                                         |
| A-5 | Low  | Nothing in the app ever sends `deleteSurface`. The canvas shows whichever surface is newest, and old surfaces stay in history.                                                                                                                                                                                                                                     | `grep deleteSurface app/src shared` returns nothing                                                        |
| A-6 | Low  | At phone width the detail panel becomes a `Sheet` whose close button is named "Close", while the desktop panel uses "Close details". The phone-width screenshot test fails on this, and because screenshot tests are opt-in, CI doesn't catch it.                                                                                                                  | `app/src/components/ui/sheet.tsx:84`, `layout/detail-panel.tsx:272`, `app/tests/a2ui-canvas.test.tsx:1194` |
| A-7 | Low  | ADK and Strands throw away all `forwardedProps`. The reason, per OpenBot's comment: the upstream `ag-ui-adk` treats a client-sent `injectA2UITool` as an instruction that can add a tool or remove a granted one. That makes the A2UI SDK pins in `agent-adk/requirements.txt` dead weight, and the upstream behaviour deserves a look from the AG-UI maintainers. | `agent-adk/src/main.py:346-352`, `shared/strands_bot.py:98-112`                                            |
| A-8 | Low  | A test fixture still uses a v0.9 catalog id.                                                                                                                                                                                                                                                                                                                       | `agent-langgraph-agui/tests/test_tool_protocol.py:639`                                                     |

### Connector and identity

| ID   | Sev  | Issue                                                                                                                                                                                                                         | Evidence                                                                                 |
| ---- | ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| C-1  | High | An organization that requires single sign-on refuses both `hostToken` and `entraScope`. The organizations most likely to require SSO lose per-user tokens.                                                                    | `docs/configuration.md:1150`, `api/openapi/apps.yaml:1380-1386`                          |
| C-2  | High | `hostToken` works only for people who signed in through embedded sign-in.                                                                                                                                                     | `docs/configuration.md:1138-1141`                                                        |
| C-3  | High | Custom MCP servers must be public HTTPS, with no private-host allowlist. Agent endpoints do get one (`AGENT_ENDPOINT_ALLOWED_HOSTS`).                                                                                         | `docs/plugins/mcp-by-url.md:99-105`                                                      |
| C-4  | Med  | There is no generic OIDC on-behalf-of or token exchange, so Okta, SAML and generic OIDC users get no delegated tokens.                                                                                                        | `docs/configuration.md:981-1150`                                                         |
| C-5  | Med  | Approval prompts depend on tool-name verbs unless a tool is annotated, so a tool named `approve_invoice` won't ask.                                                                                                           | `docs/approvals.md:46-56,144-161`                                                        |
| C-6  | Med  | Read/write classification is described three different ways. Only the CHANGELOG says it uses `readOnlyHint`.                                                                                                                  | `README.md:455`, `docs/architecture.md:400`, `CHANGELOG.md:5996-6001`                    |
| C-7  | Med  | The tenant package is only partly wired: `allowed_groups` is not enforced, package channels get no members, `knowledge.yaml` is never read, deleting an agent file doesn't retire the Bot, and the package can't grant tools. | `docs/configuration.md:1935-1999`                                                        |
| C-8  | Med  | Nothing documents how to load your own tenant package into the published image or the Helm chart.                                                                                                                             | `docker-compose.yml` mounts only `./.openbot`                                            |
| C-9  | Med  | No Cedar schema is published, and the README's list of policy attributes doesn't match `docs/architecture.md` or the in-app list.                                                                                             | `README.md:449`, `docs/architecture.md:57-74`, `app/src/lib/boundaries/rules.ts:380-415` |
| C-10 | Med  | A BYO agent receives the person's name and email unsigned, so it can't use them to authorize anything.                                                                                                                        | `docs/agent-frameworks.md:16-85`                                                         |
| C-11 | Low  | Embedding is all or nothing: the whole single-page app, with no chat-only widget.                                                                                                                                             | `app/src/lib/embed/config.ts`                                                            |
| C-12 | Low  | The generic webhook trigger's signature scheme isn't documented, and `/api/events` isn't in the OpenAPI spec.                                                                                                                 | `api/client-boundary.allow.ts:120`                                                       |
| C-13 | Low  | Members can add custom MCP servers for themselves until an admin turns that off.                                                                                                                                              | `docs/plugins/mcp-by-url.md:9-10`                                                        |
| C-14 | Low  | Framework Bots without `AGENT_TOOL_TOKEN` can't call tools, and the refusal doesn't appear in the transcript.                                                                                                                 | `docs/configuration.md:236-247`                                                          |

### Developer experience

| ID  | Sev | Issue                                                                                                                                                                                                              | Evidence                                                                                   |
| --- | --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------ |
| D-1 | Med | Eval and browser tests skip without saying why. The business-intelligence eval reports "2 skip" when `agent-langgraph-ts/node_modules` is missing, and the A2UI browser tests skip unless `OPENBOT_APP_BROWSER=1`. | `examples/business-intelligence/eval/agents.ts:50-61`, `app/tests/a2ui-canvas.test.tsx:24` |
| D-2 | Med | `bun run test` needs `helm`, `pg_dump`, Docker Compose and the release-signing tools, and fails rather than skips without them.                                                                                    | See [Test results](#test-results)                                                          |
| D-3 | Low | `playwright-core` launches by channel with a pinned browser build, with no way to pass an executable path.                                                                                                         | `app/tests/a2ui-canvas.test.tsx:128`                                                       |
| D-4 | Low | Mixed package managers: Bun at the root, npm in `agent-langgraph-ts`, uv for the Python agents.                                                                                                                    |                                                                                            |
| D-5 | Low | The image's blobs come from `pkg-containers.githubusercontent.com`, which the README doesn't mention for allowlisted networks.                                                                                     | `docker pull` output                                                                       |
| D-6 | Low | The most useful developer entry point, the business-intelligence eval with a scripted model and a real MCP data app, isn't mentioned in the README.                                                                | `examples/business-intelligence/README.md`                                                 |

## Test results

| Suite                                                                                        | Command                                                         | Result                                                                                                                                       |
| -------------------------------------------------------------------------------------------- | --------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Business-intelligence eval (scripted model, real MCP data app, CopilotKit's A2UI middleware) | `bun test examples/business-intelligence/eval/eval.test.ts`     | 6 pass after `npm ci` in `agent-langgraph-ts`; 4 pass and 2 silent skips before it                                                           |
| A2UI unit tests                                                                              | `bun test app/tests/a2ui*`                                      | 24 pass, 27 skip (browser tests, opt-in)                                                                                                     |
| A2UI canvas browser tests                                                                    | `OPENBOT_APP_BROWSER=1 bun test app/tests/a2ui-canvas.test.tsx` | 11 pass, 1 fail (issue A-6)                                                                                                                  |
| Full suite                                                                                   | `bun run test`, after the README's `bun install`                | **Didn't finish in 28 minutes** (stopped by `timeout 1700`), with 56 failures recorded by then. None of them was in A2UI or connector logic. |

The 56 full-suite failures come from three causes:

- **52 "Unhandled error between tests" in `desktop/`.** `desktop/` isn't in the root `workspaces` list, so `bun install` at the root never installs its dependencies, but root `bun test` still collects its test files. The errors are `Cannot find module 'react/jsx-dev-runtime'` (40) and `Cannot find module '@happy-dom/global-registrator'` (12).
- **Release, Helm and promotion tests.** These call `helm` (28 "Executable not found" errors), `pg_dump`, Docker Compose against real images, and the release-signing tools.
- **A handful of app tests that failed in this environment.** I didn't investigate these. Examples: "provides a shared query client for application server state" and "a write with no Idempotency-Key is given one, and sent again with it".

CI uses `bun run test:ci` (`scripts/test-ci.ts`), which shards and selects suites. A contributor following the README gets the unsharded run.

## What A2UI could take from this

- **Catalog interoperability is the gap that matters.** OpenBot speaks the v1.0 wire format correctly: `@path`/`@call` bindings, `version: "1.0"`, and `inlineCatalogs` in the renderer capabilities. Yet a basic-catalog agent still draws nothing, because a vendor catalog reuses the basic names with different props. Guidance in the spec about reusing basic component names, or a published mapping from `copilotkit/standard@1` to the basic catalog, would help agents built on either side.
- **Partial rendering is worth copying.** OpenBot splits a `createSurface` with inline components into one update per component, so one rejected component doesn't lose the surface, and the per-part rejection text goes back to the model.
- **Agents read the catalog from the run.** OpenBot's prompts tell the model to use the catalog it is sent, and the `inlineCatalogs` path in `renderer_capabilities.json` carries it. This is the spec's mechanism, used as designed.

## Appendix: reproducing the catalog check

From an OpenBot checkout with `bun install` done:

```sh
# 1. Capture the catalog OpenBot's provider advertises.
BI_EVAL_CAPTURE_TO=/tmp/capture.json bun test examples/business-intelligence/eval/eval.test.ts

# 2. Validate the A2UI basic catalog examples against it.
node validate-basic.mjs \
  "$PWD/node_modules/.bun/@copilotkit+shared@1.92.0+<hash>/node_modules/@copilotkit/shared/dist/generative-ui/validate-operation.mjs" \
  /tmp/capture.json \
  <path to a2ui>/catalogs/basic/v1/examples
```

`validate-basic.mjs`:

```js
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

const [validatorPath, capturePath, examplesDir] = process.argv.slice(2);
const { validateOperation } = await import(validatorPath);
const ui = JSON.parse(readFileSync(capturePath, "utf8")).browser.forwardedProps.copilotkit.ui["1.0"];
const inline = ui.inlineCatalogs[0];
const manifest = {
  catalogId: inline.catalogId,
  catalogIds: ui.supportedCatalogIds,
  components: inline.components,
  functions: inline.functions,
};

for (const dropCatalogId of [false, true]) {
  let ok = 0;
  let bad = 0;
  const reasons = {};
  for (const file of readdirSync(examplesDir).filter((f) => f.endsWith(".json")).sort()) {
    const sample = JSON.parse(readFileSync(join(examplesDir, file), "utf8"));
    const known = new Set();
    const created = new Set();
    let firstFail;
    for (const raw of sample.messages) {
      const op = structuredClone(raw);
      if (dropCatalogId && op.createSurface) delete op.createSurface.catalogId;
      const result = validateOperation(op, {
        manifest,
        knownSurfaces: known,
        createdSurfaces: created,
        functions: manifest.functions,
      });
      if (!result?.ok) {
        firstFail ??= result?.reason ?? JSON.stringify(result);
        continue;
      }
      if (op.createSurface) {
        known.add(op.createSurface.surfaceId);
        created.add(op.createSurface.surfaceId);
      }
    }
    if (firstFail) {
      bad++;
      (reasons[firstFail.replace(/component "[^"]+"/, 'component "…"')] ??= []).push(file);
    } else {
      ok++;
    }
  }
  console.log(`\n== ${dropCatalogId ? "catalogId removed" : "as written"}: ${ok} accepted, ${bad} rejected`);
  for (const [reason, files] of Object.entries(reasons).sort((a, b) => b[1].length - a[1].length)) {
    console.log(`${String(files.length).padStart(3)}  ${reason}   e.g. ${files[0]}`);
  }
}
```
