agent-external = 外部智能体
agent-cancel = 取消
agent-list-separator = 、
agent-not-found = 未找到 { $agent }（{ $program }）。请安装并登录，然后重新发送。
agent-summarize-prompt = 总结此页面。

agent-chat-picker = 智能体
agent-chat-new = 新建智能体
agent-chat-more = 更多
agent-chat-hidden-tabs = 隐藏的标签页
agent-chat-hidden-tabs-header = { $count } 个隐藏的标签页
agent-chat-show-hidden-tab = 在边栏中显示
agent-chat-width = 智能体宽度
agent-chat-message = 消息
agent-chat-message-placeholder = 消息
agent-chat-external-placeholder = 请在外部智能体中发出指示
agent-chat-send = 发送
agent-chat-send-tooltip = 发送（Enter）
agent-chat-stop = 停止
agent-chat-attach = 附加标签页
agent-chat-attach-none = 没有可附加的标签页
agent-chat-detach = 移除附件
agent-chat-detach-tooltip = { $title }（点按以移除）
agent-chat-compare-header = 要与当前标签页比较的标签页
agent-chat-compare-none = 没有可比较的标签页
agent-chat-external-session = 外部智能体连接
agent-chat-connect-external = 从外部智能体连接…
agent-chat-subtitle-model = { $agent } · { $model }
agent-chat-copy-command = 拷贝连接命令（Claude Code）
agent-chat-copy-config = 拷贝连接设置（MCP JSON）
agent-chat-model = 模型
agent-chat-effort = 思考深度
agent-chat-effort-low = 低
agent-chat-effort-medium = 中
agent-chat-effort-high = 高
agent-chat-default-choice = 默认
agent-chat-delegate = 让 Haiku 操作浏览器
agent-chat-delegate-tooltip = 对话仍使用所选模型，页面操作交由 Haiku 子智能体执行
agent-chat-save-recipe = 将对话制作为配方…
agent-chat-auto-approve = 无需确认页面操作
agent-chat-clear = 清除对话（/clear）
agent-chat-delete = 删除智能体
agent-chat-external-intro =
    允许在 Noctis 之外运行的智能体（如 Claude Code CLI）读取和操作“{ $space }”中的标签页。不会影响其他空间。

    从右上角的“…”拷贝连接命令或设置，然后在“终端”中运行，或粘贴到 MCP 客户端的设置中。仅在 Noctis 打开期间可以连接。操作确认和记录会显示在此智能体中。要停止连接，请删除此智能体。
agent-chat-intro = { $agent } 可以读取和操作“{ $space }”中的标签页。不会影响其他空间。
agent-chat-start = 发送消息即可在此空间中启动 Claude Code 智能体。也可以通过右上角的按钮选择智能体。
agent-chat-typing = 正在等待回复
agent-chat-prompt-settings = 编辑快捷提示

agent-notice-denied = Noctis 已拒绝 { $tool }（不允许浏览器之外的操作）
agent-notice-interrupted = 由于你使用了智能体正在操作的标签页，智能体已停止。发送消息以继续。

agent-approval-once = { $agent } 想要执行以下操作。请确认后再允许。
agent-approval-reason-label = 原因
agent-approval-site = { $agent } 想要在此网站上执行“{ $action }”
# Subject of the confirmations above when the agent's name is unknown.
agent-name-unknown = 智能体
agent-approval-allow-once = 允许一次
agent-approval-allow-site = 在此网站上允许
agent-approval-read-in-column = 在智能体栏中阅读
agent-approval-allowed-once = 已允许（仅此一次）
agent-approval-allowed-site = 已允许（可在“网站权限”中撤销）
agent-approval-deny = 不允许
agent-approval-denied = 未允许
agent-approval-show-tab = 显示标签页

agent-risk-password-input = 在密码栏中输入
agent-risk-card-input = 输入银行卡信息
agent-risk-password-form = 提交包含密码的表单
agent-risk-card-form = 提交包含银行卡信息的表单
agent-risk-form = 提交“{ $label }”表单（可能无法撤销，如购买或删除）
agent-risk-button = 按下“{ $label }”（可能无法撤销，如购买或删除）
agent-risk-frame = 在无法检查内容的嵌入框架内点按或按下 Return 键
agent-risk-fetch = 发送带 Cookie 的 { $method } 请求（{ $url }）
agent-risk-fetch-body = 内容（{ $length } 个字符）：
agent-risk-fetch-headers = 智能体添加的标头（{ $count } 个）：
agent-risk-fetch-redirect = 跟随此请求的重定向（无法事先知道其去向）
agent-risk-upload = 将工作文件夹中的文件传给页面（{ $files }）
agent-risk-recipient = 接收方：{ $origin }
agent-risk-in-frame = 嵌入在 { $page } 中的 { $frame } 框架内
agent-risk-devtools = 运行网页检查器命令 { $method }（可读写 Cookie 和存储的数据、运行脚本或拦截请求）
agent-risk-devtools-params = 参数（{ $length } 个字符）：
agent-risk-script = 运行可读取 Cookie 和存储的数据、与其他网站通信，或点按按钮和提交表单的脚本
agent-risk-script-first = 在 { $site } 上运行脚本（如果允许，此对话可继续在此网站上运行脚本而不再询问，始终需要确认的脚本除外）
agent-risk-dialog-confirm = 对网页的询问“{ $message }”回答“好”
agent-risk-dialog-prompt = 在网页的输入提示“{ $message }”中输入“{ $text }”并回答“好”
agent-risk-script-code = 脚本（{ $length } 个字符）：
agent-risk-network-mock = 更改与 { $url } 匹配的 URL 的请求或响应（对此标签页访问的所有网站生效）
agent-risk-mock-only-method = 仅限 { $method } 请求
agent-risk-mock-only-body = 仅限正文与 { $pattern } 匹配的请求
agent-risk-mock-response-stage = 在服务器应答后替换真实响应
agent-risk-mock-fail = 以网络错误使其失败（{ $error }）
agent-risk-mock-status = 以状态 { $status } 应答
agent-risk-mock-content-type = 内容类型：{ $kind }
agent-risk-mock-response-headers = 响应标头：
agent-risk-mock-response-body = 响应正文（页面会当作网站发送的内容接收）：
agent-risk-mock-file = 用工作文件夹中 { $path } 的内容应答（页面会收到这些内容）
agent-risk-mock-redirect = 改为发送到 { $url }
agent-risk-mock-method = 将方法改为 { $method }
agent-risk-mock-headers = 设置以下请求标头：
agent-risk-mock-body = 将请求正文替换为：
agent-risk-extra-headers = 为此标签页访问的所有网站上的每个请求添加以下标头（直到移除）：
agent-upload-screenshot = 最后一张截图（“{ $title }”，{ $url }）
agent-risk-upload-screenshot = 将{ $source }作为 { $name } 传给页面
agent-risk-init-script = 从现在起在此标签页打开的每个网页和每个网站上，先于网页自身的脚本运行此脚本，直到将其移除
agent-risk-text-replace = 替换此网页以及从现在起在此标签页打开的每个网页上的文本，直到将其停止：
agent-risk-text-replace-pair = “{ $from }”→“{ $to }”
agent-risk-file-page = 在这台 Mac 上的文件（{ $url }）中操作（网站权限不适用）
agent-risk-file-read = 读取这台 Mac 上的文件（{ $url }）（网站权限不适用）
agent-risk-file-frames = 还包括此页面框架中显示的 { $count } 个文件：
agent-risk-frames-unchecked = 未能检查此页面的所有框架，因此它可能还显示其他文件
agent-risk-unknown-page = 在没有网站的网页（{ $url }）中操作（网站权限不适用）
agent-risk-cookies-read = 读取 { $site } 的 Cookie（包括登录 Cookie）
agent-risk-cookies-change = 更改 { $site } 的 Cookie
agent-risk-heap-snapshot = 将页面的内存快照保存到工作文件夹（可能包含页面数据）

agent-tool-list-tabs = 列出标签页
agent-tool-page-snapshot = 读取页面结构
agent-tool-page-text = 读取页面文本
agent-tool-page-selection = 读取所选文本
agent-tool-page-screenshot = 截屏
agent-tool-search-history = 搜索历史记录
agent-tool-list-bookmarks = 查看书签
agent-tool-click = 点按
agent-tool-type = 输入
agent-tool-press-key = 按键
agent-tool-select-option = 选择
agent-tool-scroll = 滚动
agent-tool-wait-for = 等待
agent-tool-navigate = 打开页面
agent-tool-back = 返回
agent-tool-forward = 前进
agent-tool-reload = 重新载入
agent-tool-open-tab = 打开标签页
agent-tool-close-tab = 关闭标签页
agent-tool-fetch = 向网站发送请求
agent-tool-upload-file = 传递文件
agent-tool-batch = 执行多个操作
agent-tool-devtools-command = 网页检查器命令
agent-tool-network-mock = 模拟网络请求
agent-tool-har-export = 将网络流量存储为 HAR
agent-tool-emulate = 模拟设备
agent-tool-hover = 悬停
agent-tool-drag = 拖移
agent-tool-upload-image = 传递图像
agent-tool-network-response = 读取网络详情
agent-tool-devtools-events = 读取 Web 检查器事件
agent-tool-performance = 测量性能
agent-tool-cookies = 使用 Cookie
agent-tool-run = 运行程序
agent-tool-flow-start = 开始录制流程
agent-tool-flow-save = 保存流程
agent-tool-flow-list = 查看流程
agent-tool-flow-run = 运行流程
agent-tool-gif-creator = 录制 GIF
agent-tool-browser-config = 查看浏览器设置
agent-tool-delegate = 让 Haiku 操作

agent-prompts = 快捷提示
agent-prompts-row-description = { $text }（{ $target }，{ $delivery }）
agent-prompts-add = 添加提示
agent-prompts-add-description = 设定名称、提示内容、要传递的标签页和发送方式后，即会添加一个按钮。
agent-prompts-add-button = 添加…
agent-prompts-move-up = 上移
agent-prompts-move-down = 下移
agent-prompts-edit-button = 编辑…
agent-prompts-delete = 删除
agent-prompts-delete-ask = 删除…
agent-prompts-delete-title = 要删除“{ $name }”吗？
agent-prompts-delete-message = 其按钮将从智能体栏中移除。
agent-prompts-add-title = 添加提示
agent-prompts-add-confirm = 添加
agent-prompts-edit-title = 编辑提示
agent-prompts-save = 存储
agent-prompts-editor-message = 点按按钮会将提示连同目标标签页一起传给智能体。
agent-prompts-name-label = 名称：
agent-prompts-text-label = 提示：
agent-prompts-target-label = 标签页：
agent-prompts-delivery-label = 操作：
agent-prompts-name-placeholder = 比较标签页
agent-prompts-text-placeholder = 比较附加的两个页面，并用表格总结差异。

agent-prompt-target-page = 当前页面
agent-prompt-target-page-and-other = 当前页面和另一个标签页
agent-prompt-target-space-tabs = 空间中的所有标签页
agent-prompt-target-none = 无
agent-prompt-delivery-send = 立即发送
agent-prompt-delivery-insert = 放入消息栏

# Default quick prompts, created in the UI language. The texts ask for the answer in this language.
agent-prompt-default-summarize-name = 总结此页面
agent-prompt-default-summarize-text = 用 3 到 5 行总结此页面的要点。如果页面不是简体中文，请用简体中文撰写总结。
agent-prompt-default-explain-name = 通俗解释
agent-prompt-default-explain-text = 请用没有背景知识的人也能理解的方式解释此页面的内容，并拆解说明其中的专业术语。请用简体中文回答。
agent-prompt-default-compare-name = 比较标签页
agent-prompt-default-compare-text = 比较附加的两个页面，并用表格总结它们的共同点和不同点。请用简体中文回答。

agent-clients = 外部智能体
agent-clients-allow-connections = 允许智能体连接
agent-clients-allow-connections-description = 关闭后，外部智能体无法连接（终端中的智能体、下方注册的程序，以及使用拷贝的连接设置的智能体）。在智能体栏中对话的智能体不受影响。
agent-clients-allow-connections-note = 关闭后，外部智能体无法连接。智能体栏中的智能体不受影响。
agent-clients-default-space = 外部智能体的连接空间
agent-clients-default-space-description = 除非在环境变量中指定了其他空间（见下方），否则外部智能体会连接到此空间。尚未选择时，可在首次连接的确认中选择，或创建一个智能体专用空间。每个程序在每个空间只需允许一次。
agent-clients-connect-space = 按项目的连接空间
agent-clients-connect-space-description = 要让项目连接到其他空间，请在智能体的环境变量中指定。
agent-clients-create-on-connect = { $space } - 连接时创建
agent-clients-registered = 已在 { $file } 中注册。
agent-clients-registered-status = 已注册
agent-clients-unregister = 取消注册
agent-clients-registered-elsewhere = { $file } 中注册的是其他位置的 Noctis。
agent-clients-reregister = 重新注册…
agent-clients-not-registered = 将 Noctis 注册到 { $file }。
agent-clients-register = 注册…
agent-clients-test-build = 测试版本中不可用，因此你的代理设置保持不变。
agent-clients-unknown-space = 未知空间
agent-clients-approved = { $name }（{ $space }）
agent-clients-revoke = 撤销…
agent-clients-change-failed = 无法更改 { $client } 的设置
agent-clients-registered-title = 已将 Noctis 注册到 { $client }
agent-clients-registered-message = 重新启动 { $client } 即可使用（正在运行的会话不会加载新添加的 MCP 服务器）。首次连接时，会询问是否允许连接以及要连接到哪个空间。
agent-clients-revoke-title = 要撤销“{ $name }”的连接权限吗？
agent-clients-revoke-message = 如已连接则会断开。对话记录会保留。下次连接时会再次询问。
agent-clients-more = 更多
agent-clients-show-content = 显示添加的内容…
agent-clients-show-in-finder = 在访达中显示
agent-clients-confirm-title = 要在 { $client } 中注册 Noctis 吗？
agent-clients-confirm-command = Noctis 将运行以下命令：
agent-clients-confirm-file = 将向 { $file } 添加以下内容：
agent-clients-content-title = 已添加到 { $client } 的内容
agent-clients-copy = 拷贝
agent-clients-close = 关闭
agent-clients-manual-command = 请在终端中运行此命令，然后重新启动 { $client }。
agent-clients-manual-file = 请手动将此内容添加到 { $file }（例如现有设置对象中），然后重新启动 { $client }。

agent-client-connect-title = “{ $name }”想要连接到 Noctis
agent-client-connect-message =
    { $path }

    如果允许，它可以读取和操作“{ $space }”空间中的标签页（操作确认仍会显示在智能体栏中）。
agent-client-connect-choose-message =
    { $path }

    如果允许，它可以读取和操作所选空间中的标签页（操作确认仍会显示在智能体栏中）。
agent-client-use-space = 使用“{ $space }”
agent-client-create-space = 创建智能体专用空间（{ $space }）
agent-client-create-space-note = 可与你自己的标签页分开。登录状态与同一配置文件的其他空间共享。
agent-client-space-failed-title = 未能连接“{ $name }”
agent-client-space-failed-message = 无法创建或保存连接所用的空间。再次连接即可重新选择。
agent-client-changed-message = 选择期间程序或空间发生了变化。再次连接即可重新选择。
agent-client-create-connect-message =
    { $path }

    将在“{ $profile }”中创建智能体专用空间（{ $space }）并连接。如果允许，它可以读取和操作该空间中的标签页（操作确认仍会显示在智能体栏中）。登录状态与“{ $profile }”的其他空间共享。
agent-client-create-allow = 创建并允许
agent-client-allow = 允许
agent-client-deny = 不允许
agent-client-bridge-missing = 未找到 noctis-agent
agent-client-claude-missing = 未找到 claude 命令（请安装 Claude Code）
agent-client-home-missing = 未设置 HOME
agent-client-unreadable = 无法读取 { $file }（未做更改）

agent-translate-no-translation = 回复中没有译文
agent-translate-unreadable = 无法读取回复
agent-translate-program-missing = 未找到 { $program }
agent-translate-launch-failed = 无法启动 { $program }：{ $error }
agent-translate-failed = { $program } 失败：{ $error }

agent-assistant-device-not-eligible = 此 Mac 不支持 Apple 智能。
agent-assistant-not-enabled = Apple 智能已关闭。请在“系统设置”的“Apple 智能与 Siri”中将其打开。
agent-assistant-not-ready = Apple 智能正在准备中。请稍后再试。
agent-assistant-unavailable = Apple 智能不可用。

agent-explain-working = 正在解释…
agent-explain-continue = 交给智能体继续
agent-explain-unavailable =
    { $reason }
    使用“交给智能体继续”可让右侧的智能体进行解释。
agent-explain-failed = 无法解释。{ $error }
# Replaces list markers in the explanation; include a trailing space if the language uses one.
agent-explain-bullet = •
agent-explain-chat-prompt =
    解释此页面的以下部分。

    { $quote }
