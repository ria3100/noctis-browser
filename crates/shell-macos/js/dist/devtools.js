// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
(function() {
	// src/entries/devtools.ts
	const install = () => {
		const rules = [];
		let nextRule = 1;
		const base64 = (text) => {
			const bytes = new TextEncoder().encode(text);
			let binary = "";
			for (let i = 0; i < bytes.length; i += 32768) binary += String.fromCharCode(...bytes.subarray(i, i + 32768));
			return btoa(binary);
		};
		const agentFor = (domain) => {
			const agent = WI.mainTarget?.[`${domain}Agent`];
			if (!agent) throw new Error(`unknown domain: ${domain}`);
			return agent;
		};
		const command = (agent, name) => {
			const found = agent[name];
			if (typeof found?.invoke !== "function") throw new Error(`unknown command: ${name}`);
			return found;
		};
		const interception = (url) => ({
			url,
			stage: "request",
			isRegex: true,
			caseSensitive: false
		});
		const observer = WI.NetworkObserver.prototype;
		const original = observer.requestIntercepted;
		observer.requestIntercepted = function(requestId, request) {
			const rule = rules.find((r) => r.regex.test(request.url) && (!r.method || r.method === request.method));
			if (!rule) return original.call(this, requestId, request);
			rule.hits += 1;
			const agent = this._target.NetworkAgent;
			(rule.block ? command(agent, "interceptRequestWithError").invoke({
				requestId,
				errorType: "General"
			}) : command(agent, "interceptRequestWithResponse").invoke({
				requestId,
				content: base64(rule.body),
				base64Encoded: true,
				mimeType: rule.contentType,
				status: rule.status,
				statusText: "",
				headers: {
					"Content-Type": rule.contentType,
					...rule.headers
				}
			})).catch(() => command(agent, "interceptContinue").invoke({
				requestId,
				stage: "request"
			}).catch(() => {}));
		};
		const describe = (rule) => ({
			id: rule.id,
			url: rule.url,
			method: rule.method || void 0,
			hits: rule.hits,
			response: rule.block ? "blocked" : {
				status: rule.status,
				content_type: rule.contentType
			}
		});
		const ready = async () => {
			const runtime = WI.mainTarget?.RuntimeAgent;
			if (!runtime) return false;
			return command(runtime, "evaluate").invoke({ expression: "1" }).then(() => true, () => false);
		};
		const raw = (method, params) => {
			const [domain = "", name] = method.split(".");
			const agent = agentFor(domain);
			if (!name || typeof agent[name]?.invoke !== "function") throw new Error(`unknown command: ${method}`);
			return command(agent, name).invoke(params || {});
		};
		const addMock = async (spec) => {
			let regex;
			try {
				regex = new RegExp(spec.url, "i");
			} catch (e) {
				throw new Error(`url is not a valid regular expression: ${e.message}`, { cause: e });
			}
			const rule = {
				id: `m${nextRule++}`,
				url: spec.url,
				regex,
				method: spec.method ? spec.method.toUpperCase() : null,
				status: spec.status ?? 200,
				contentType: spec.content_type || "application/json",
				headers: spec.headers || {},
				body: spec.body ?? "",
				block: spec.block,
				hits: 0
			};
			const agent = agentFor("Network");
			await command(agent, "setInterceptionEnabled").invoke({ enabled: true }).catch(() => {});
			await command(agent, "addInterception").invoke(interception(rule.url));
			rules.push(rule);
			return describe(rule);
		};
		const removeInterception = (url) => command(agentFor("Network"), "removeInterception").invoke(interception(url)).catch(() => {});
		const removeMock = async (id) => {
			const index = rules.findIndex((r) => r.id === id);
			if (index < 0) throw new Error(`no mock ${id}`);
			const [rule] = rules.splice(index, 1);
			if (rule && !rules.some((r) => r.url === rule.url)) await removeInterception(rule.url);
			return { removed: id };
		};
		const clearMocks = async () => {
			const urls = [...new Set(rules.map((r) => r.url))];
			rules.length = 0;
			for (const url of urls) await removeInterception(url);
			return { cleared: urls.length };
		};
		const har = async (filter) => {
			const resources = [];
			for (const frame of WI.networkManager.frames) {
				if (frame.mainResource) resources.push(frame.mainResource);
				for (const resource of frame.resourceCollection) resources.push(resource);
			}
			const chosen = resources.filter((r) => !filter || r.url.includes(filter));
			const archive = await WI.HARBuilder.buildArchive(chosen);
			return {
				entries: chosen.length,
				har: JSON.stringify(archive, null, 1)
			};
		};
		const appearance = async ({ color_scheme, media }) => {
			const page = agentFor("Page");
			if (color_scheme !== void 0) {
				const value = color_scheme === "light" ? "Light" : color_scheme === "dark" ? "Dark" : null;
				if (typeof page.overrideUserPreference?.invoke === "function") {
					const name = InspectorBackend.Enum?.Page?.UserPreferenceName?.PrefersColorScheme ?? "PrefersColorScheme";
					await page.overrideUserPreference.invoke(value ? {
						name,
						value
					} : { name });
				} else if (typeof page.setForcedAppearance?.invoke === "function") await page.setForcedAppearance.invoke(value ? { appearance: value } : {});
				else throw new Error("this macOS cannot emulate the color scheme");
			}
			if (media !== void 0) {
				if (typeof page.setEmulatedMedia?.invoke !== "function") throw new Error("this macOS cannot emulate CSS media");
				await page.setEmulatedMedia.invoke({ media: media || "" });
			}
			return true;
		};
		const reset = async () => {
			await clearMocks();
			await appearance({
				color_scheme: null,
				media: null
			}).catch(() => {});
			return true;
		};
		const call = (c) => {
			switch (c.fn) {
				case "ready": return ready();
				case "command": return raw(c.args.method, c.args.params);
				case "add_mock": return addMock(c.args);
				case "remove_mock": return removeMock(c.args.id);
				case "list_mocks": return rules.map(describe);
				case "clear_mocks": return clearMocks();
				case "har": return har(c.args.filter);
				case "appearance": return appearance(c.args);
				case "reset": return reset();
				default: throw new Error(`unknown call: ${JSON.stringify(c)}`);
			}
		};
		return { call };
	};
	window.__noctisDevtools ??= install();
})();
