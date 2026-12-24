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
  postData?: string;
}

interface InspectorResponse {
  url: string;
  status: number;
  statusText: string;
  mimeType: string;
  headers: Record<string, string>;
}

interface InspectorTimingData {
  startTime?: number;
  domainLookupStart?: number;
  domainLookupEnd?: number;
  connectStart?: number;
  connectEnd?: number;
  requestStart?: number;
  responseStart?: number;
  responseEnd?: number;
}

interface InspectorResource {
  url: string;
  requestIdentifier?: string;
  requestMethod?: string;
  requestHeaders?: Record<string, string>;
  requestData?: string | null;
  requestSentTimestamp?: number;
  responseHeaders?: Record<string, string>;
  statusCode?: number;
  statusText?: string;
  type?: string;
  mimeType?: string;
  size?: number;
  finished?: boolean;
  failed?: boolean;
  failureReasonText?: string | null;
  timingData?: InspectorTimingData;
  requestContent(): Promise<{ rawContent?: string; rawBase64Encoded?: boolean }>;
}

interface InspectorMessage {
  method: string;
  params?: unknown;
}

interface InspectorConnection {
  _dispatchEvent(this: InspectorConnection, message: InspectorMessage): void;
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
  responseIntercepted(
    this: InspectorNetworkObserver,
    requestId: string,
    response: InspectorResponse,
  ): void;
}

declare const WI: {
  mainTarget?: InspectorTarget;
  NetworkObserver: { prototype: InspectorNetworkObserver };
  networkManager: { frames: InspectorFrame[] };
  HARBuilder: { buildArchive(resources: InspectorResource[]): Promise<unknown> };
  domManager?: { requestDocument(callback: (document: { id: number } | null) => void): void };
};

declare const InspectorBackend: {
  Connection: { prototype: InspectorConnection };
  Enum?: { Page?: { UserPreferenceName?: { PrefersColorScheme?: string } } };
};
