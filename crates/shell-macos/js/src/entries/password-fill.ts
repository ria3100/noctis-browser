// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Evaluates to a function that fills a login form of the top frame: the focused password field
// (or the first visible one) and the user name field of its form. Returns whether a password
// field was filled.
import { fillLogin } from "../page/login.ts";

export default fillLogin;
