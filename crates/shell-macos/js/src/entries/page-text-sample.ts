// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Evaluates to a short sample of the page's text, for telling its language on the device.
import { textSample } from "../shared/text-sample.ts";

const SAMPLE_CHARS = 600;

export default textSample(document.body, SAMPLE_CHARS);
