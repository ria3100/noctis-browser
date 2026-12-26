// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Evaluates to whether the page shows nothing yet.
import { isBlank } from "../shared/blank-page.ts";

export default isBlank(document);
