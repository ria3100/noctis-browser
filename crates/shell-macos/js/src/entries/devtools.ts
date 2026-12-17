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

interface Rule {
  id: string;
  url: string;
  regex: RegExp;
  method: string | null;
  status: number;
  contentType: string;
  headers: Partial<Record<string, string>>;
  body: string;
  block: boolean;
  hits: number;
}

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

  const interception = (url: string) => ({
    url,
    stage: "request",
    isRegex: true,
    caseSensitive: false,
  });

  const observer = WI.NetworkObserver.prototype;
  // oxlint-disable-next-line typescript/unbound-method -- called below with the observer as receiver
  const original = observer.requestIntercepted;
  observer.requestIntercepted = function (requestId, request) {
    const rule = rules.find(
      (r) => r.regex.test(request.url) && (!r.method || r.method === request.method),
    );
    if (!rule) return original.call(this, requestId, request);
    rule.hits += 1;
    const agent = this._target.NetworkAgent;
    const answer = rule.block
      ? command(agent, "interceptRequestWithError").invoke({ requestId, errorType: "General" })
      : command(agent, "interceptRequestWithResponse").invoke({
          requestId,
          content: base64(rule.body),
          base64Encoded: true,
          mimeType: rule.contentType,
          status: rule.status,
          statusText: "",
          headers: { "Content-Type": rule.contentType, ...rule.headers },
        });
    // If answering fails, let the request through so the page doesn't hang.
    answer.catch(() =>
      command(agent, "interceptContinue")
        .invoke({ requestId, stage: "request" })
        .catch(() => {}),
    );
  };

  const describe = (rule: Rule) => ({
    id: rule.id,
    url: rule.url,
    method: rule.method || undefined,
    hits: rule.hits,
    response: rule.block ? "blocked" : { status: rule.status, content_type: rule.contentType },
  });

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
    if (!name || typeof agent[name]?.invoke !== "function") {
      throw new Error(`unknown command: ${method}`);
    }
    return command(agent, name).invoke(params || {});
  };

  const addMock = async (spec: MockSpec) => {
    let regex: RegExp;
    try {
      regex = new RegExp(spec.url, "i");
    } catch (e) {
      throw new Error(`url is not a valid regular expression: ${(e as Error).message}`, {
        cause: e,
      });
    }
    const rule: Rule = {
      id: `m${nextRule++}`,
      url: spec.url,
      regex,
      method: spec.method ? spec.method.toUpperCase() : null,
      status: spec.status ?? 200,
      contentType: spec.content_type || "application/json",
      headers: spec.headers || {},
      body: spec.body ?? "",
      block: spec.block,
      hits: 0,
    };
    const agent = agentFor("Network");
    // The inspector (Local Overrides) may already have enabled interception.
    await command(agent, "setInterceptionEnabled")
      .invoke({ enabled: true })
      .catch(() => {});
    await command(agent, "addInterception").invoke(interception(rule.url));
    rules.push(rule);
    return describe(rule);
  };

  const removeInterception = (url: string) =>
    command(agentFor("Network"), "removeInterception")
      .invoke(interception(url))
      .catch(() => {});

  const removeMock = async (id: string) => {
    const index = rules.findIndex((r) => r.id === id);
    if (index < 0) throw new Error(`no mock ${id}`);
    const [rule] = rules.splice(index, 1);
    // Keep intercepting while another rule uses the same URL.
    if (rule && !rules.some((r) => r.url === rule.url)) await removeInterception(rule.url);
    return { removed: id };
  };

  const clearMocks = async () => {
    const urls = [...new Set(rules.map((r) => r.url))];
    rules.length = 0;
    for (const url of urls) await removeInterception(url);
    return { cleared: urls.length };
  };

  // HAR of traffic recorded since attaching, limited to URLs containing `filter`.
  const har = async (filter: string | null) => {
    const resources: InspectorResource[] = [];
    for (const frame of WI.networkManager.frames) {
      if (frame.mainResource) resources.push(frame.mainResource);
      for (const resource of frame.resourceCollection) resources.push(resource);
    }
    const chosen = resources.filter((r) => !filter || r.url.includes(filter));
    const archive = await WI.HARBuilder.buildArchive(chosen);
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
