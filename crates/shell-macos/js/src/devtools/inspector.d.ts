// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The parts of the Web Inspector frontend (WebInspectorUI.framework) that devtools.ts uses.
// These are WebKit internals; only what is called here is declared.

interface InspectorCommand {
  invoke(params: Record<string, unknown>): Promise<unknown>;
}

type InspectorAgent = Partial<Record<string, InspectorCommand>>;

interface InspectorTarget {
  RuntimeAgent?: InspectorAgent;
  NetworkAgent: InspectorAgent;
  [agent: `${string}Agent`]: InspectorAgent | undefined;
}

interface InspectorRequest {
  url: string;
  method: string;
}

interface InspectorResource {
  url: string;
}

interface InspectorFrame {
  mainResource?: InspectorResource;
  resourceCollection: Iterable<InspectorResource>;
}

interface InspectorNetworkObserver {
  _target: InspectorTarget;
  requestIntercepted(
    this: InspectorNetworkObserver,
    requestId: string,
    request: InspectorRequest,
  ): void;
}

declare const WI: {
  mainTarget?: InspectorTarget;
  NetworkObserver: { prototype: InspectorNetworkObserver };
  networkManager: { frames: InspectorFrame[] };
  HARBuilder: { buildArchive(resources: InspectorResource[]): Promise<unknown> };
};

declare const InspectorBackend: {
  Enum?: { Page?: { UserPreferenceName?: { PrefersColorScheme?: string } } };
};
