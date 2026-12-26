agent-external = External Agent
agent-cancel = Cancel
agent-list-separator = {", "}
agent-not-found = { $agent } ({ $program }) was not found. Install it and sign in, then send again.
agent-summarize-prompt = Summarize this page.

agent-chat-picker = Agent
agent-chat-new = New Agent
agent-chat-more = More
agent-chat-hidden-tabs = Hidden Tabs
agent-chat-hidden-tabs-header = { $count ->
        [one] 1 hidden tab
       *[other] { $count } hidden tabs
    }
agent-chat-show-hidden-tab = Show in the sidebar
agent-chat-width = Agent width
agent-chat-message = Message
agent-chat-message-placeholder = Message
agent-chat-external-placeholder = Give instructions from the external agent
agent-chat-send = Send
agent-chat-send-tooltip = Send (Enter)
agent-chat-stop = Stop
agent-chat-attach = Attach Tab
agent-chat-attach-none = No Tabs to Attach
agent-chat-detach = Remove Attachment
agent-chat-detach-tooltip = { $title } (click to remove)
agent-chat-compare-header = Tab to Compare with the Current Tab
agent-chat-compare-none = No Tabs to Compare
agent-chat-external-session = External Agent Connection
agent-chat-connect-external = Connect from External Agent…
agent-chat-subtitle-model = { $agent } · { $model }
agent-chat-copy-command = Copy Connection Command (Claude Code)
agent-chat-copy-config = Copy Connection Settings (MCP JSON)
agent-chat-model = Model
agent-chat-effort = Thinking Effort
agent-chat-effort-low = Low
agent-chat-effort-medium = Medium
agent-chat-effort-high = High
agent-chat-default-choice = Default
agent-chat-delegate = Let Haiku Operate the Browser
agent-chat-delegate-tooltip = The conversation stays on the chosen model; page actions are handed to a Haiku subagent
agent-chat-save-recipe = Make Recipe from Conversation…
agent-chat-auto-approve = Don’t Confirm Page Actions
agent-chat-clear = Clear Conversation (/clear)
agent-chat-delete = Delete Agent
agent-chat-external-intro =
    Lets an agent running outside Noctis (such as the Claude Code CLI) read and operate the tabs in “{ $space }”. Other spaces are not touched.

    Copy the connection command or settings from “…” at the top right, then run it in Terminal or paste it into your MCP client’s settings. The agent can connect only while Noctis is open. Confirmations and the record of actions appear in this agent. To stop the connection, delete this agent.
agent-chat-intro = { $agent } can read and operate the tabs in “{ $space }”. Other spaces are not touched.
agent-chat-start = Send a message to start a Claude Code agent in this space. You can also choose an agent with the button at the top right.
agent-chat-typing = Waiting for a reply
agent-chat-prompt-settings = Edit quick prompts

agent-notice-denied = Noctis refused { $tool } (actions outside the browser are not allowed)
agent-notice-interrupted = The agent was stopped because you used a tab it was operating. Send a message to continue.

agent-approval-once = { $agent } wants to do the following. Check it before allowing it.
agent-approval-reason-label = Reason
agent-approval-site = { $agent } wants to use “{ $action }” on this site
# Subject of the confirmations above when the agent's name is unknown.
agent-name-unknown = The agent
agent-approval-allow-once = Allow Once
agent-approval-allow-site = Allow on This Site
agent-approval-read-in-column = Read in Agent Column
agent-approval-allowed-once = Allowed (this time only)
agent-approval-allowed-site = Allowed (you can revoke this in Site Permissions)
agent-approval-deny = Don’t Allow
agent-approval-denied = Not allowed
agent-approval-show-tab = Show Tab

agent-risk-password-input = Typing into a password field
agent-risk-card-input = Entering card details
agent-risk-password-form = Submitting a form with a password
agent-risk-card-form = Submitting a form with card details
agent-risk-form = Submitting the “{ $label }” form (it may be irreversible, such as a purchase or deletion)
agent-risk-button = Pressing “{ $label }” (it may be irreversible, such as a purchase or deletion)
agent-risk-frame = Clicking or pressing Return inside an embedded frame whose content could not be checked
agent-risk-fetch = Sending a { $method } request with cookies ({ $url })
agent-risk-fetch-body = { $length ->
        [one] Content (1 character):
       *[other] Content ({ $length } characters):
    }
agent-risk-fetch-headers = { $count ->
        [one] Header added by the agent:
       *[other] Headers added by the agent ({ $count }):
    }
agent-risk-fetch-redirect = Following a redirect of this request, whose destination is not known beforehand
agent-risk-upload = Passing files from the work folder to the page ({ $files })
agent-risk-recipient = Recipient: { $origin }
agent-risk-in-frame = Inside a frame from { $frame } embedded in { $page }
agent-risk-devtools = Running the Web Inspector command { $method } (it can read and write cookies and stored data, run scripts, or intercept requests)
agent-risk-devtools-params = { $length ->
        [one] Parameters (1 character):
       *[other] Parameters ({ $length } characters):
    }
agent-risk-script = Running a script that can read cookies and stored data, communicate with other sites, or click buttons and submit forms
agent-risk-script-first = Running a script on { $site } (if you allow it, this conversation can keep running scripts on this site without asking, except ones that are always confirmed)
agent-risk-dialog-confirm = Answering OK to the page’s question “{ $message }”
agent-risk-dialog-prompt = Entering “{ $text }” in the page’s prompt “{ $message }” and answering OK
agent-risk-script-code = { $length ->
        [one] Script (1 character):
       *[other] Script ({ $length } characters):
    }
agent-risk-network-mock = Changing the requests or responses of URLs matching { $url } (this applies on every site the tab visits)
agent-risk-mock-only-method = Only { $method } requests
agent-risk-mock-only-body = Only requests whose body matches { $pattern }
agent-risk-mock-response-stage = After the server answers, replacing the real response
agent-risk-mock-fail = Failing them with a network error ({ $error })
agent-risk-mock-status = Answering with status { $status }
agent-risk-mock-content-type = Content type: { $kind }
agent-risk-mock-response-headers = Response headers:
agent-risk-mock-response-body = Response body (the page receives it as if the site sent it):
agent-risk-mock-file = Answering them with the contents of { $path } from the work folder, which the page receives
agent-risk-mock-redirect = Sending them to { $url } instead
agent-risk-mock-method = Changing their method to { $method }
agent-risk-mock-headers = Setting these request headers:
agent-risk-mock-body = Replacing the request body with:
agent-risk-extra-headers = Adding these headers to every request on every site this tab visits, until they are removed:
agent-upload-screenshot = the last screenshot, of “{ $title }” ({ $url })
agent-risk-upload-screenshot = Passing { $source } to the page as { $name }
agent-risk-init-script = Running this script before the page’s own scripts on every page and every site this tab opens from now on, until it is removed
agent-risk-text-replace = Replacing text on this page and on every page this tab opens from now on, until it is stopped:
agent-risk-text-replace-pair = “{ $from }” → “{ $to }”
agent-risk-file-page = Acting on a file on this Mac ({ $url }), which site permissions do not cover
agent-risk-file-read = Reading a file on this Mac ({ $url }), which site permissions do not cover
agent-risk-file-frames =
    { $count ->
        [one] Also includes a file shown in a frame on this page:
       *[other] Also includes { $count } files shown in frames on this page:
    }
agent-risk-frames-unchecked = Not every frame on this page could be checked, so it may show other files too
agent-risk-unknown-page = Acting on a page without a site ({ $url }), which site permissions do not cover
agent-risk-cookies-read = Reading the cookies of { $site } (including sign-in cookies)
agent-risk-cookies-change = Changing the cookies of { $site }
agent-risk-heap-snapshot = Saving a memory snapshot of the page to the work folder (it can contain the page’s data)

agent-tool-list-tabs = List tabs
agent-tool-page-snapshot = Read the page structure
agent-tool-page-text = Read the page text
agent-tool-page-selection = Read the selected text
agent-tool-page-screenshot = Take a screenshot
agent-tool-search-history = Search history
agent-tool-list-bookmarks = View bookmarks
agent-tool-click = Click
agent-tool-type = Type
agent-tool-press-key = Press a key
agent-tool-select-option = Select
agent-tool-scroll = Scroll
agent-tool-wait-for = Wait
agent-tool-navigate = Open a page
agent-tool-back = Go back
agent-tool-forward = Go forward
agent-tool-reload = Reload
agent-tool-open-tab = Open a tab
agent-tool-close-tab = Close a tab
agent-tool-fetch = Send a request to the site
agent-tool-upload-file = Pass a file
agent-tool-batch = Run several actions
agent-tool-devtools-command = Web Inspector command
agent-tool-network-mock = Mock network requests
agent-tool-har-export = Save network traffic as HAR
agent-tool-emulate = Emulate a device
agent-tool-hover = Hover
agent-tool-drag = Drag
agent-tool-upload-image = Pass an image
agent-tool-network-response = Read network details
agent-tool-devtools-events = Read Web Inspector events
agent-tool-performance = Measure performance
agent-tool-cookies = Use cookies
agent-tool-run = Run a program
agent-tool-flow-start = Start recording a flow
agent-tool-flow-save = Save a flow
agent-tool-flow-list = View flows
agent-tool-flow-run = Run a flow
agent-tool-gif-creator = Record a GIF
agent-tool-browser-config = View browser settings
agent-tool-delegate = Let Haiku operate

agent-prompts = Quick Prompts
agent-prompts-row-description = { $text } ({ $target }, { $delivery })
agent-prompts-add = Add prompt
agent-prompts-add-description = Choose a name, the prompt, the tabs to pass along and how to send it, and a button is added.
agent-prompts-add-button = Add…
agent-prompts-move-up = Move Up
agent-prompts-move-down = Move Down
agent-prompts-edit-button = Edit…
agent-prompts-delete = Delete
agent-prompts-delete-ask = Delete…
agent-prompts-delete-title = Delete “{ $name }”?
agent-prompts-delete-message = Its button is removed from the agent column.
agent-prompts-add-title = Add Prompt
agent-prompts-add-confirm = Add
agent-prompts-edit-title = Edit Prompt
agent-prompts-save = Save
agent-prompts-editor-message = Clicking the button passes the prompt to the agent along with the target tabs.
agent-prompts-name-label = Name:
agent-prompts-text-label = Prompt:
agent-prompts-target-label = Tabs:
agent-prompts-delivery-label = Action:
agent-prompts-name-placeholder = Compare tabs
agent-prompts-text-placeholder = Compare the two attached pages and summarize the differences in a table.

agent-prompt-target-page = Current Page
agent-prompt-target-page-and-other = Current Page and One More Tab
agent-prompt-target-space-tabs = All Tabs in the Space
agent-prompt-target-none = None
agent-prompt-delivery-send = Send Immediately
agent-prompt-delivery-insert = Put in the Message Field

# Default quick prompts, created in the UI language. The texts ask for the answer in this language.
agent-prompt-default-summarize-name = Summarize this page
agent-prompt-default-summarize-text = Summarize the key points of this page in 3 to 5 lines. If the page is not in English, write the summary in English.
agent-prompt-default-explain-name = Explain simply
agent-prompt-default-explain-text = Explain the content of this page so that someone without background knowledge can understand it, breaking down any technical terms.
agent-prompt-default-compare-name = Compare tabs
agent-prompt-default-compare-text = Compare the two attached pages and summarize what they have in common and how they differ in a table.

agent-clients = External Agents
agent-clients-allow-connections = Allow agent connections
agent-clients-allow-connections-description = When off, external agents can’t connect: agents in the terminal, programs registered below, and ones using copied connection settings. Agents you talk to in the agent column are not affected.
agent-clients-allow-connections-note = When off, external agents can’t connect. Agents in the agent column are not affected.
agent-clients-default-space = Space for External Agents
agent-clients-default-space-description = External agents connect to this space unless their environment names another one (see below). Until one is chosen, the first connection lets you choose it or create a space for agents. You’re asked to allow each program once per space.
agent-clients-connect-space = Space per Project
agent-clients-connect-space-description = To connect a project to another space, set it in the agent’s environment.
agent-clients-create-on-connect = { $space } - Created on Connection
agent-clients-registered = Registered in { $file }.
agent-clients-registered-status = Registered
agent-clients-unregister = Unregister
agent-clients-registered-elsewhere = A Noctis from another location is registered in { $file }.
agent-clients-reregister = Register Again…
agent-clients-not-registered = Registers Noctis in { $file }.
agent-clients-register = Register…
agent-clients-test-build = Not available in a test build, so your agents’ settings stay as they are.
agent-clients-unknown-space = Unknown space
agent-clients-approved = { $name } ({ $space })
agent-clients-revoke = Revoke…
agent-clients-change-failed = Couldn’t change the settings of { $client }
agent-clients-registered-title = Noctis was registered in { $client }
agent-clients-registered-message = Start { $client } again to use it: sessions already running don’t load newly added MCP servers. When it first connects, you are asked whether to allow the connection and which space to connect to.
agent-clients-revoke-title = Revoke the connection permission of “{ $name }”?
agent-clients-revoke-message = It is disconnected if connected. The conversation record is kept. You will be asked again the next time it connects.
agent-clients-more = More
agent-clients-show-content = Show Added Content…
agent-clients-show-in-finder = Show in Finder
agent-clients-confirm-title = Register Noctis in { $client }?
agent-clients-confirm-command = Noctis runs this command:
agent-clients-confirm-file = This is added to { $file }:
agent-clients-content-title = Added to { $client }
agent-clients-copy = Copy
agent-clients-close = Close
agent-clients-manual-command = Run this command in Terminal, then start { $client } again.
agent-clients-manual-file = Add this to { $file } by hand (for example, inside the existing settings object), then start { $client } again.

agent-client-connect-title = “{ $name }” wants to connect to Noctis
agent-client-connect-message =
    { $path }

    If you allow it, it can read and operate the tabs in the “{ $space }” space (action confirmations still appear in the agent column).
agent-client-connect-choose-message =
    { $path }

    If you allow it, it can read and operate the tabs in the space you choose (action confirmations still appear in the agent column).
agent-client-use-space = Use “{ $space }”
agent-client-create-space = Create a Space for Agents ({ $space })
agent-client-create-space-note = Keeps them apart from your own tabs. Sign-ins are shared with the other spaces of the same profile.
agent-client-space-failed-title = “{ $name }” was not connected
agent-client-space-failed-message = The space for the connection could not be created or saved. Connect again to choose once more.
agent-client-changed-message = The program or the spaces changed while you were choosing. Connect again to choose once more.
agent-client-create-connect-message =
    { $path }

    This creates a space for agents ({ $space }) in “{ $profile }” and connects to it. If you allow it, it can read and operate the tabs in that space (action confirmations still appear in the agent column). Sign-ins are shared with the other spaces of “{ $profile }”.
agent-client-create-allow = Create and Allow
agent-client-allow = Allow
agent-client-deny = Don’t Allow
agent-client-bridge-missing = noctis-agent was not found
agent-client-claude-missing = The claude command was not found (install Claude Code)
agent-client-home-missing = HOME is not set
agent-client-unreadable = Couldn’t read { $file } (it was not changed)

agent-translate-no-translation = The reply has no translation
agent-translate-unreadable = The reply could not be read
agent-translate-program-missing = { $program } was not found
agent-translate-launch-failed = Couldn’t launch { $program }: { $error }
agent-translate-failed = { $program } failed: { $error }

agent-assistant-device-not-eligible = Apple Intelligence is not available on this Mac.
agent-assistant-not-enabled = Apple Intelligence is turned off. Turn it on in Apple Intelligence & Siri in System Settings.
agent-assistant-not-ready = Apple Intelligence is being prepared. Try again later.
agent-assistant-unavailable = Apple Intelligence is not available.

agent-explain-working = Explaining…
agent-explain-continue = Continue with Agent
agent-explain-unavailable =
    { $reason }
    Use “Continue with Agent” to ask the agent on the right to explain it.
agent-explain-failed = Couldn’t explain it. { $error }
# Replaces list markers in the explanation; include a trailing space if the language uses one.
agent-explain-bullet = •{" "}
agent-explain-chat-prompt =
    Explain the following part of this page.

    { $quote }
