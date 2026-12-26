// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Evaluates to a promise of whether the page shows something, or is due for a look.
import { filled } from "../shared/blank-page.ts";

export default filled(document);
