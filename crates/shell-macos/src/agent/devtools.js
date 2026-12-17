// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Agent developer tools, run inside the windowless Web Inspector frontend.
// Protocol commands go through WI.mainTarget's <Domain>Agent objects.
// Network mocks hook NetworkObserver.requestIntercepted: requests matching an agent rule are
// answered here, everything else goes to the inspector (e.g. the user's Local Overrides).
(() => {
  if (window.__noctisDevtools) return;

  // { id, url, regex, method, status, contentType, headers, body, block, hits }
  const rules = [];
  let nextRule = 1;

  const base64 = (text) => {
    const bytes = new TextEncoder().encode(text);
    let binary = "";
    for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    return btoa(binary);
  };

  const agentFor = (domain) => {
    const agent = WI.mainTarget?.[`${domain}Agent`];
    if (!agent) throw new Error(`unknown domain: ${domain}`);
    return agent;
  };

  const interception = (rule) => ({ url: rule.url, stage: "request", isRegex: true, caseSensitive: false });

  const observer = WI.NetworkObserver.prototype;
  const original = observer.requestIntercepted;
  observer.requestIntercepted = function (requestId, request) {
    const rule = rules.find((r) => r.regex.test(request.url) && (!r.method || r.method === request.method));
    if (!rule) return original.call(this, requestId, request);
    rule.hits += 1;
    const agent = this._target.NetworkAgent;
    const answer = rule.block
      ? agent.interceptRequestWithError.invoke({ requestId, errorType: "General" })
      : agent.interceptRequestWithResponse.invoke({
        requestId,
        content: base64(rule.body),
        base64Encoded: true,
        mimeType: rule.contentType,
        status: rule.status,
        statusText: "",
        headers: { "Content-Type": rule.contentType, ...rule.headers },
      });
    // If answering fails, let the request through so the page doesn't hang.
    answer.catch(() => agent.interceptContinue.invoke({ requestId, stage: "request" }).catch(() => {}));
  };

  const describe = (rule) => ({
    id: rule.id, url: rule.url, method: rule.method || undefined, hits: rule.hits,
    response: rule.block ? "blocked" : { status: rule.status, content_type: rule.contentType },
  });

  window.__noctisDevtools = {
    // Round-trips to confirm the connection works.
    async ready() {
      if (!WI.mainTarget?.RuntimeAgent) return false;
      return WI.mainTarget.RuntimeAgent.evaluate.invoke({ expression: "1" }).then(() => true, () => false);
    },

    // Sends a raw inspector protocol command.
    async command({ method, params }) {
      const [domain, name] = String(method).split(".");
      const agent = agentFor(domain);
      if (!name || typeof agent[name]?.invoke !== "function") throw new Error(`unknown command: ${method}`);
      return agent[name].invoke(params || {});
    },

    async addMock(spec) {
      let regex;
      try {
        regex = new RegExp(spec.url, "i");
      } catch (e) {
        throw new Error(`url is not a valid regular expression: ${e.message}`);
      }
      const rule = {
        id: `m${nextRule++}`, url: spec.url, regex, method: spec.method ? String(spec.method).toUpperCase() : null,
        status: spec.status ?? 200, contentType: spec.content_type || "application/json",
        headers: spec.headers || {}, body: spec.body ?? "", block: !!spec.block, hits: 0,
      };
      const agent = agentFor("Network");
      // The inspector (Local Overrides) may already have enabled interception.
      await agent.setInterceptionEnabled.invoke({ enabled: true }).catch(() => {});
      await agent.addInterception.invoke(interception(rule));
      rules.push(rule);
      return describe(rule);
    },

    async removeMock({ id }) {
      const index = rules.findIndex((r) => r.id === id);
      if (index < 0) throw new Error(`no mock ${id}`);
      const [rule] = rules.splice(index, 1);
      // Keep intercepting while another rule uses the same URL.
      if (!rules.some((r) => r.url === rule.url)) {
        await agentFor("Network").removeInterception.invoke(interception(rule)).catch(() => {});
      }
      return { removed: id };
    },

    listMocks() {
      return rules.map(describe);
    },

    async clearMocks() {
      const urls = [...new Set(rules.map((r) => r.url))];
      rules.length = 0;
      for (const url of urls) {
        await agentFor("Network").removeInterception.invoke(interception({ url })).catch(() => {});
      }
      return { cleared: urls.length };
    },

    // HAR of traffic recorded since attaching, limited to URLs containing `filter`.
    async har({ filter }) {
      const resources = [];
      for (const frame of WI.networkManager.frames) {
        if (frame.mainResource) resources.push(frame.mainResource);
        for (const resource of frame.resourceCollection) resources.push(resource);
      }
      const chosen = resources.filter((r) => !filter || String(r.url).includes(filter));
      const archive = await WI.HARBuilder.buildArchive(chosen);
      return { entries: chosen.length, har: JSON.stringify(archive, null, 1) };
    },

    // Overrides color scheme and CSS media; null restores the default.
    async appearance({ color_scheme, media }) {
      const page = agentFor("Page");
      if (color_scheme !== undefined) {
        const value = { light: "Light", dark: "Dark" }[color_scheme];
        if (typeof page.overrideUserPreference?.invoke === "function") {
          // Omitting `value` restores the default.
          const name = InspectorBackend.Enum?.Page?.UserPreferenceName?.PrefersColorScheme ?? "PrefersColorScheme";
          await page.overrideUserPreference.invoke(value ? { name, value } : { name });
        } else if (typeof page.setForcedAppearance?.invoke === "function") {
          await page.setForcedAppearance.invoke(value ? { appearance: value } : {});
        } else {
          throw new Error("this macOS cannot emulate the color scheme");
        }
      }
      if (media !== undefined) {
        if (typeof page.setEmulatedMedia?.invoke !== "function") throw new Error("this macOS cannot emulate CSS media");
        await page.setEmulatedMedia.invoke({ media: media || "" });
      }
      return true;
    },

    // Undoes everything the agent changed.
    async reset() {
      await this.clearMocks();
      await this.appearance({ color_scheme: null, media: null }).catch(() => {});
      return true;
    },
  };
})();
