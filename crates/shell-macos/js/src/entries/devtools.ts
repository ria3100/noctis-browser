// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Agent developer tools, run inside the windowless Web Inspector frontend.
// Protocol commands go through WI.mainTarget's <Domain>Agent objects.
// Network mocks hook NetworkObserver.requestIntercepted: requests matching an agent rule are
// answered here, everything else goes to the inspector (e.g. the user's Local Overrides).
import type { Appearance } from "../generated/Appearance.ts";
import type { DevtoolsCall } from "../generated/DevtoolsCall.ts";
import type { MockSpec } from "../generated/MockSpec.ts";
import type { Overrides } from "../generated/Overrides.ts";
import type { ResponseQuery } from "../generated/ResponseQuery.ts";
import {
  headerValue,
  redactBody,
  redactHar,
  redactHeaders,
  summarizeHeap,
  summarizeTimeline,
  textReplaceScript,
  withoutScreenshots,
} from "../devtools/analysis.ts";
import { type ConsoleEntry, type ConsoleMessage, consoleEntry } from "../devtools/console.ts";
import { eventParams } from "../devtools/events.ts";
import { type InlineStyles, type MatchedStyles, shortenStyles } from "../devtools/styles.ts";
import type { StyleQuery } from "../generated/StyleQuery.ts";

interface Rule {
  id: string;
  url: string;
  regex: RegExp;
  method: string | null;
  bodyPattern: RegExp | null;
  stage: "request" | "response";
  spec: MockSpec;
  hits: number;
}

interface RecordedEvent {
  method: string;
  params: unknown;
  /** Milliseconds since the frontend started. */
  time: number;
}

const MAX_EVENTS = 1000;
const MAX_EVENT_CHARS = 2000;
const MAX_RESPONSES = 200;
const MAX_CONSOLE = 1000;

const install = () => {
  const rules: Rule[] = [];
  let nextRule = 1;

  const base64 = (text: string): string => {
    const bytes = new TextEncoder().encode(text);
    let binary = "";
    for (let i = 0; i < bytes.length; i += 0x8000) {
      binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    }
    return btoa(binary);
  };

  const agentFor = (domain: string): InspectorAgent => {
    const agent = WI.mainTarget?.[`${domain}Agent`];
    if (!agent) throw new Error(`unknown domain: ${domain}`);
    return agent;
  };

  const command = (agent: InspectorAgent, name: string): InspectorCommand => {
    const found = agent[name];
    if (typeof found?.invoke !== "function") throw new Error(`unknown command: ${name}`);
    return found;
  };

  const interception = (url: string, stage: string) => ({
    url,
    stage,
    isRegex: true,
    caseSensitive: false,
  });

  const delay = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  const findRule = (stage: string, request: InspectorRequest) =>
    rules.find(
      (r) =>
        r.stage === stage &&
        r.regex.test(request.url) &&
        (!r.method || r.method === request.method) &&
        (!r.bodyPattern || r.bodyPattern.test(request.postData ?? "")),
    );

  const content = (spec: MockSpec): string | null =>
    spec.body_base64 ?? (spec.body !== null ? base64(spec.body) : null);

  const answerRequest = async (agent: InspectorAgent, requestId: string, rule: Rule) => {
    const { spec } = rule;
    if (spec.delay_ms) await delay(spec.delay_ms);
    if (spec.error) {
      return command(agent, "interceptRequestWithError").invoke({
        requestId,
        errorType: spec.error,
      });
    }
    if (spec.modify) {
      const { url, method, headers, post_data } = spec.modify;
      const params: Record<string, unknown> = { requestId };
      if (url) params.url = url;
      if (method) params.method = method.toUpperCase();
      if (headers) params.headers = headers;
      if (post_data !== null) params.postData = base64(post_data);
      return command(agent, "interceptWithRequest").invoke(params);
    }
    const type = spec.content_type || "application/json";
    return command(agent, "interceptRequestWithResponse").invoke({
      requestId,
      content: content(spec) ?? "",
      base64Encoded: true,
      mimeType: type,
      status: spec.status ?? 200,
      statusText: "",
      headers: { "Content-Type": type, ...spec.headers },
    });
  };

  const answerResponse = async (
    agent: InspectorAgent,
    requestId: string,
    response: InspectorResponse,
    rule: Rule,
  ) => {
    const { spec } = rule;
    if (spec.delay_ms) await delay(spec.delay_ms);
    const body = content(spec) ?? "";
    const type = spec.content_type || response.mimeType;
    return command(agent, "interceptWithResponse").invoke({
      requestId,
      content: body,
      base64Encoded: true,
      mimeType: type,
      status: spec.status ?? response.status,
      statusText: spec.status ? "" : response.statusText,
      headers: {
        ...response.headers,
        ...(spec.content_type ? { "Content-Type": spec.content_type } : {}),
        ...spec.headers,
      },
    });
  };

  const observer = WI.NetworkObserver.prototype;
  // oxlint-disable-next-line typescript/unbound-method -- called below with the observer as receiver
  const originalRequest = observer.requestIntercepted;
  observer.requestIntercepted = function (requestId, request) {
    const rule = findRule("request", request);
    if (!rule) return originalRequest.call(this, requestId, request);
    rule.hits += 1;
    const agent = this._target.NetworkAgent;
    // If answering fails, let the request through so the page doesn't hang.
    answerRequest(agent, requestId, rule).catch(() =>
      command(agent, "interceptContinue")
        .invoke({ requestId, stage: "request" })
        .catch(() => {}),
    );
  };
  // oxlint-disable-next-line typescript/unbound-method -- called below with the observer as receiver
  const originalResponse = observer.responseIntercepted;
  observer.responseIntercepted = function (requestId, response) {
    const rule = findRule("response", { url: response.url, method: "" });
    if (!rule) return originalResponse.call(this, requestId, response);
    rule.hits += 1;
    const agent = this._target.NetworkAgent;
    answerResponse(agent, requestId, response, rule).catch(() =>
      command(agent, "interceptContinue")
        .invoke({ requestId, stage: "response" })
        .catch(() => {}),
    );
  };

  // Events of the domains the agent used, newest last.
  const watched = new Set<string>();
  const events: RecordedEvent[] = [];
  let droppedEvents = 0;
  let timeline: unknown[] | null = null;
  // Console messages since attaching, across navigations, newest last.
  const consoleEntries: ConsoleEntry[] = [];
  let droppedConsole = 0;
  let consoleAttached = false;
  // While the backend sends its stored messages again for us, the frontend has seen them already.
  let replaying = false;
  const keepConsole = (entry: ConsoleEntry) => {
    consoleEntries.push(entry);
    if (consoleEntries.length > MAX_CONSOLE) {
      consoleEntries.shift();
      droppedConsole += 1;
    }
  };
  const recordConsole = (message: InspectorMessage): boolean => {
    const params = (message.params ?? {}) as Record<string, unknown>;
    switch (message.method) {
      case "Console.messageAdded":
        keepConsole(consoleEntry(params.message as ConsoleMessage, new Date()));
        return replaying;
      case "Console.messageRepeatCountUpdated": {
        const last = consoleEntries.at(-1);
        if (last && typeof params.count === "number") last.repeated = params.count;
        return false;
      }
      case "Page.frameNavigated": {
        const frame = params.frame as { parentId?: string; url?: string } | undefined;
        if (frame && !frame.parentId) {
          keepConsole({
            level: "info",
            time: new Date().toISOString(),
            text: "(the page navigated)",
            navigated_to: frame.url ?? "",
          });
        }
        return false;
      }
      default:
        return false;
    }
  };
  const connection = InspectorBackend.Connection.prototype;
  // oxlint-disable-next-line typescript/unbound-method -- called below with the connection as receiver
  const originalDispatch = connection._dispatchEvent;
  connection._dispatchEvent = function (message) {
    const [domain = ""] = message.method.split(".");
    if (timeline && message.method === "Timeline.eventRecorded") {
      timeline.push((message.params as { record: unknown }).record);
    }
    if (recordConsole(message)) return undefined;
    if (watched.has(domain)) {
      events.push({ method: message.method, params: message.params, time: performance.now() });
      if (events.length > MAX_EVENTS) {
        events.shift();
        droppedEvents += 1;
      }
    }
    return originalDispatch.call(this, message);
  };

  const readEvents = (prefix: string | null, limit: number, clear: boolean) => {
    const chosen = events.filter((e) => !prefix || e.method.startsWith(prefix));
    const max = Math.min(Math.max(limit || 50, 1), MAX_EVENTS);
    const list = chosen.slice(-max).map((e) => {
      const shown = eventParams(e.method, e.params ?? {});
      const params = JSON.stringify(shown);
      return {
        method: e.method,
        time_ms: Math.round(e.time),
        params:
          params.length > MAX_EVENT_CHARS ? `${params.slice(0, MAX_EVENT_CHARS)}… (cut)` : shown,
      };
    });
    const result = {
      domains: [...watched],
      total: chosen.length,
      dropped: droppedEvents,
      events: list,
    };
    if (clear) {
      events.length = 0;
      droppedEvents = 0;
    }
    return result;
  };

  // Asks the backend to send the page's stored console messages again, so that those logged
  // before this script was installed are kept too.
  const attach = async () => {
    if (consoleAttached) return true;
    consoleAttached = true;
    const agent = agentFor("Console");
    consoleEntries.length = 0;
    replaying = true;
    try {
      await command(agent, "disable").invoke({});
      await command(agent, "enable").invoke({});
    } finally {
      replaying = false;
    }
    return true;
  };

  const readConsole = async (clear: boolean) => {
    await attach();
    const result = { dropped: droppedConsole, entries: consoleEntries.slice() };
    if (clear) {
      consoleEntries.length = 0;
      droppedConsole = 0;
    }
    return result;
  };

  let inheritedProperties: Set<string> | null = null;

  const matchedStyles = async ({ path, ancestors, hide_value_rules }: StyleQuery) => {
    const css = agentFor("CSS");
    const dom = agentFor("DOM");
    await command(css, "enable")
      .invoke({})
      .catch(() => {});
    if (!inheritedProperties) {
      const supported = (await command(css, "getSupportedCSSProperties").invoke({})) as {
        cssProperties?: { name: string; inherited?: boolean }[];
      };
      inheritedProperties = new Set(
        (supported.cssProperties ?? []).filter((p) => p.inherited).map((p) => p.name),
      );
    }
    // Through the frontend's DOM manager, so the node ids stay the ones it knows.
    const root = WI.domManager
      ? await new Promise<{ id: number } | null>((resolve) =>
          WI.domManager?.requestDocument(resolve),
        )
      : {
          id: ((await command(dom, "getDocument").invoke({})) as { root: { nodeId: number } }).root
            .nodeId,
        };
    if (!root) throw new Error("the page's document is not available");
    const { nodeId } = (await command(dom, "querySelector").invoke({
      nodeId: root.id,
      selector: path,
    })) as { nodeId?: number };
    if (!nodeId) throw new Error("the element is no longer on the page");
    const matched = (await command(css, "getMatchedStylesForNode").invoke({
      nodeId,
      includePseudo: true,
      includeInherited: true,
    })) as MatchedStyles;
    const inline = (await command(css, "getInlineStylesForNode")
      .invoke({ nodeId })
      .catch(() => ({}))) as InlineStyles;
    return shortenStyles(matched, inline, inheritedProperties, ancestors, hide_value_rules);
  };

  const describe = (rule: Rule) => {
    const { spec } = rule;
    return {
      id: rule.id,
      url: rule.url,
      stage: rule.stage,
      method: rule.method || undefined,
      body_pattern: spec.body_pattern || undefined,
      delay_ms: spec.delay_ms || undefined,
      hits: rule.hits,
      response: spec.error
        ? `fails with ${spec.error}`
        : spec.modify
          ? { modified: spec.modify }
          : { status: spec.status ?? (rule.stage === "response" ? "original" : 200) },
    };
  };

  // Round-trips to confirm the connection works.
  const ready = async (): Promise<boolean> => {
    const runtime = WI.mainTarget?.RuntimeAgent;
    if (!runtime) return false;
    return command(runtime, "evaluate")
      .invoke({ expression: "1" })
      .then(
        () => true,
        () => false,
      );
  };

  // Sends a raw inspector protocol command.
  const raw = (method: string, params: Record<string, unknown>) => {
    const [domain = "", name] = method.split(".");
    const agent = agentFor(domain);
    watched.add(domain);
    if (!name || typeof agent[name]?.invoke !== "function") {
      throw new Error(`unknown command: ${method}`);
    }
    return command(agent, name).invoke(params || {});
  };

  const regexOf = (name: string, text: string): RegExp => {
    try {
      return new RegExp(text, "i");
    } catch (e) {
      throw new Error(`${name} is not a valid regular expression: ${(e as Error).message}`, {
        cause: e,
      });
    }
  };

  const ERRORS = ["General", "AccessControl", "Cancellation", "Timeout"];

  const addMock = async (spec: MockSpec) => {
    const stage = spec.stage === "response" ? "response" : "request";
    if (spec.stage && spec.stage !== "request" && spec.stage !== "response") {
      throw new Error(`unknown stage ${spec.stage}; use request or response`);
    }
    if (spec.error && !ERRORS.includes(spec.error)) {
      throw new Error(`unknown error ${spec.error}; use ${ERRORS.join(", ")}`);
    }
    if (stage === "response" && (spec.error || spec.modify)) {
      throw new Error("error and modify work only at the request stage");
    }
    // WebKit cannot keep the real body while changing a response.
    if (stage === "response" && content(spec) === null) {
      throw new Error("the response stage needs body or path (the real body cannot be kept)");
    }
    const rule: Rule = {
      id: `m${nextRule++}`,
      url: spec.url,
      regex: regexOf("url", spec.url),
      method: spec.method ? spec.method.toUpperCase() : null,
      bodyPattern: spec.body_pattern ? regexOf("body_pattern", spec.body_pattern) : null,
      stage,
      spec,
      hits: 0,
    };
    const agent = agentFor("Network");
    // The inspector (Local Overrides) may already have enabled interception.
    await command(agent, "setInterceptionEnabled")
      .invoke({ enabled: true })
      .catch(() => {});
    await command(agent, "addInterception").invoke(interception(rule.url, stage));
    rules.push(rule);
    return describe(rule);
  };

  const removeInterception = (url: string, stage: string) =>
    command(agentFor("Network"), "removeInterception")
      .invoke(interception(url, stage))
      .catch(() => {});

  const removeMock = async (id: string) => {
    const index = rules.findIndex((r) => r.id === id);
    if (index < 0) throw new Error(`no mock ${id}`);
    const [rule] = rules.splice(index, 1);
    // Keep intercepting while another rule uses the same URL and stage.
    if (rule && !rules.some((r) => r.url === rule.url && r.stage === rule.stage)) {
      await removeInterception(rule.url, rule.stage);
    }
    return { removed: id };
  };

  const clearMocks = async () => {
    const keys = new Map(rules.map((r) => [`${r.stage} ${r.url}`, r]));
    rules.length = 0;
    for (const rule of keys.values()) await removeInterception(rule.url, rule.stage);
    return { cleared: keys.size };
  };

  const allResources = (): InspectorResource[] => {
    const resources: InspectorResource[] = [];
    for (const frame of WI.networkManager.frames) {
      if (frame.mainResource) resources.push(frame.mainResource);
      for (const resource of frame.resourceCollection) resources.push(resource);
    }
    return resources.toSorted(
      (a, b) => (a.requestSentTimestamp ?? 0) - (b.requestSentTimestamp ?? 0),
    );
  };

  const ms = (from: number | undefined, to: number | undefined): number | undefined =>
    typeof from === "number" && typeof to === "number" && from > 0 && to >= from
      ? Math.round((to - from) * 1000)
      : undefined;

  const responses = async (q: ResponseQuery) => {
    let list = allResources();
    if (q.request_id) list = list.filter((r) => r.requestIdentifier === q.request_id);
    if (q.url) list = list.filter((r) => r.url.includes(q.url ?? ""));
    if (q.method) list = list.filter((r) => r.requestMethod === q.method?.toUpperCase());
    const total = list.length;
    list = q.all || q.request_id ? list.slice(-MAX_RESPONSES) : list.slice(-1);
    const max = Math.max(q.max_chars || (q.all ? 2000 : 5000), 100);
    const out = [];
    for (const r of list) {
      const t = r.timingData;
      const item: Record<string, unknown> = {
        request_id: r.requestIdentifier,
        url: r.url,
        method: r.requestMethod,
        status: r.statusCode,
        status_text: r.statusText,
        type: r.type,
        mime_type: r.mimeType,
        failed: r.failed || undefined,
        error: r.failureReasonText || undefined,
        request_headers: redactHeaders(r.requestHeaders),
        response_headers: redactHeaders(r.responseHeaders),
        request_body: r.requestData
          ? redactBody(r.requestData, headerValue(r.requestHeaders, "content-type")).slice(0, max)
          : undefined,
        size: r.size,
        timing_ms: t
          ? {
              total: ms(t.startTime, t.responseEnd),
              dns: ms(t.domainLookupStart, t.domainLookupEnd),
              connect: ms(t.connectStart, t.connectEnd),
              waiting: ms(t.requestStart, t.responseStart),
              download: ms(t.responseStart, t.responseEnd),
            }
          : undefined,
      };
      if (q.body && r.finished) {
        const result = await r.requestContent().catch(() => null);
        if (result && typeof result.rawContent === "string") {
          item.body = result.rawBase64Encoded
            ? `(binary, ${result.rawContent.length} base64 characters)`
            : redactBody(result.rawContent, r.mimeType ?? "").slice(0, max);
          item.body_truncated = !result.rawBase64Encoded && result.rawContent.length > max;
        }
      }
      out.push(item);
    }
    return { total, returned: out.length, requests: out };
  };

  // Page settings changed by emulate, kept so the bootstrap script can be rebuilt.
  let initScript: string | null = null;
  let textPairs: [string, string][] | null = null;

  const preference = async (name: string, value: string | null) => {
    const page = agentFor("Page");
    await command(page, "overrideUserPreference").invoke(value ? { name, value } : { name });
  };

  const overrides = async (o: Overrides) => {
    const page = agentFor("Page");
    const network = agentFor("Network");
    const done: string[] = [];
    if (o.reduced_motion !== undefined) {
      const value =
        o.reduced_motion === "reduce" ? "Reduce" : o.reduced_motion ? "NoPreference" : null;
      await preference("PrefersReducedMotion", value);
      done.push("reduced motion");
    }
    if (o.contrast !== undefined) {
      const value = o.contrast === "more" ? "More" : o.contrast ? "NoPreference" : null;
      await preference("PrefersContrast", value);
      done.push("contrast");
    }
    const setting = async (name: string, value: boolean | null | undefined, label: string) => {
      if (value === undefined) return;
      await command(page, "overrideSetting").invoke(
        value === null ? { setting: name } : { setting: name, value },
      );
      done.push(label);
    };
    await setting("ScriptEnabled", o.javascript, "JavaScript (applies after a reload)");
    await setting("ImagesEnabled", o.images, "images");
    if (o.cache !== undefined) {
      await command(network, "setResourceCachingDisabled").invoke({ disabled: o.cache === false });
      done.push("cache");
    }
    if (o.extra_headers !== undefined) {
      await command(network, "setExtraHTTPHeaders").invoke({ headers: o.extra_headers ?? {} });
      done.push("extra headers");
    }
    if (o.init_script !== undefined || o.text_replace !== undefined) {
      if (o.init_script !== undefined) initScript = o.init_script;
      if (o.text_replace !== undefined) textPairs = o.text_replace?.length ? o.text_replace : null;
      const replace = textPairs ? textReplaceScript(textPairs) : "";
      const source = [initScript ?? "", replace].filter(Boolean).join("\n;\n");
      await command(page, "setBootstrapScript").invoke(source ? { source } : {});
      if (o.init_script !== undefined) done.push("init script (applies from the next load)");
      if (replace) {
        await command(agentFor("Runtime"), "evaluate").invoke({ expression: replace });
      }
      if (o.text_replace !== undefined) done.push("text replacement");
    }
    return done;
  };

  const timelineStart = async () => {
    const agent = agentFor("Timeline");
    timeline = [];
    await command(agent, "start").invoke({ maxCallStackDepth: 5 });
    return { recording: true };
  };

  const timelineStop = async () => {
    if (!timeline)
      throw new Error("the timeline is not recording; call performance with action start first");
    await command(agentFor("Timeline"), "stop").invoke({});
    // Records arrive as events; give the last ones a moment.
    await delay(200);
    const records = withoutScreenshots(timeline);
    timeline = null;
    return { summary: summarizeTimeline(records), data: JSON.stringify(records) };
  };

  const heapSnapshot = async (className: string | null) => {
    const result = (await command(agentFor("Heap"), "snapshot").invoke({})) as {
      snapshotData: string;
    };
    return { summary: summarizeHeap(result.snapshotData, className), data: result.snapshotData };
  };

  // HAR of traffic recorded since attaching, limited to URLs containing `filter`.
  const har = async (filter: string | null) => {
    const chosen = allResources().filter((r) => !filter || r.url.includes(filter));
    const archive = redactHar(await WI.HARBuilder.buildArchive(chosen));
    return { entries: chosen.length, har: JSON.stringify(archive, null, 1) };
  };

  // Overrides color scheme and CSS media; null restores the default, absent leaves it unchanged.
  const appearance = async ({ color_scheme, media }: Appearance) => {
    const page = agentFor("Page");
    if (color_scheme !== undefined) {
      const value = color_scheme === "light" ? "Light" : color_scheme === "dark" ? "Dark" : null;
      if (typeof page.overrideUserPreference?.invoke === "function") {
        // Omitting `value` restores the default.
        const name =
          InspectorBackend.Enum?.Page?.UserPreferenceName?.PrefersColorScheme ??
          "PrefersColorScheme";
        await page.overrideUserPreference.invoke(value ? { name, value } : { name });
      } else if (typeof page.setForcedAppearance?.invoke === "function") {
        await page.setForcedAppearance.invoke(value ? { appearance: value } : {});
      } else {
        throw new Error("this macOS cannot emulate the color scheme");
      }
    }
    if (media !== undefined) {
      if (typeof page.setEmulatedMedia?.invoke !== "function") {
        throw new Error("this macOS cannot emulate CSS media");
      }
      await page.setEmulatedMedia.invoke({ media: media || "" });
    }
    return true;
  };

  // Undoes everything the agent changed.
  const reset = async () => {
    await clearMocks();
    await appearance({ color_scheme: null, media: null }).catch(() => {});
    if (timeline) await timelineStop().catch(() => {});
    const all = {
      reduced_motion: null,
      contrast: null,
      javascript: null,
      images: null,
      cache: null,
      extra_headers: null,
      init_script: null,
      text_replace: null,
    };
    for (const [key, value] of Object.entries(all)) {
      await overrides({ [key]: value }).catch(() => {});
    }
    watched.clear();
    events.length = 0;
    consoleEntries.length = 0;
    droppedConsole = 0;
    return true;
  };

  const call = (c: DevtoolsCall): unknown => {
    switch (c.fn) {
      case "ready":
        return ready();
      case "command":
        return raw(c.args.method, c.args.params);
      case "add_mock":
        return addMock(c.args);
      case "remove_mock":
        return removeMock(c.args.id);
      case "list_mocks":
        return rules.map(describe);
      case "clear_mocks":
        return clearMocks();
      case "har":
        return har(c.args.filter);
      case "appearance":
        return appearance(c.args);
      case "overrides":
        return overrides(c.args);
      case "events":
        return readEvents(c.args.prefix, c.args.limit, c.args.clear);
      case "timeline_start":
        return timelineStart();
      case "timeline_stop":
        return timelineStop();
      case "heap_snapshot":
        return heapSnapshot(c.args.class_name);
      case "gc":
        return command(agentFor("Heap"), "gc").invoke({});
      case "responses":
        return responses(c.args);
      case "attach":
        return attach();
      case "console":
        return readConsole(c.args.clear);
      case "matched_styles":
        return matchedStyles(c.args);
      case "reset":
        return reset();
      default: {
        const unknown: never = c;
        throw new Error(`unknown call: ${JSON.stringify(unknown)}`);
      }
    }
  };
  return { call };
};

declare global {
  interface Window {
    __noctisDevtools?: { call(c: DevtoolsCall): unknown };
  }
}

window.__noctisDevtools ??= install();
