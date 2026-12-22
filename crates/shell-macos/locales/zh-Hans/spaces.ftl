spaces-personal = 个人
spaces-main = 主空间

spaces-new-tab = 新建标签页
spaces-new-space = 新建空间…
spaces-new-tab-in-named-space = 在“{ $name }”中打开新标签页
# VoiceOver label of a space heading; pressing it makes the space current.
spaces-header-accessibility = { $name }，空间
spaces-collapse = 折叠“{ $name }”
spaces-expand = 展开“{ $name }”
spaces-strip = 空间
spaces-strip-profile = { $profile }（{ $spaces }）
spaces-strip-item =
    { $mark ->
        [busy] { $name }，正在运行
        [attention] { $name }，需要注意
        [unread] { $name }，未读通知
       *[none] { $name }
    }
spaces-edit-menu = 编辑空间…
spaces-delete-menu = 删除空间…
spaces-run-recipe = 运行配方

spaces-new-title = 新建空间
spaces-create = 创建
spaces-edit-title = 编辑空间
spaces-save = 存储
spaces-cancel = 取消
spaces-editor-description = 同一配置文件中的空间共享登录状态（Cookie）、历史记录和书签。
spaces-editor-name = 名称：
spaces-editor-name-placeholder = 工作
spaces-editor-key = 键：
spaces-editor-key-note =
    可使用小写字母、数字、- 和 _。
    用于工作文件夹（~/.noctis/…），并与配置文件的键一起用于外部智能体的 NOCTIS_CONNECT_SPACE（配置文件/空间）。
spaces-editor-key-taken = 此键已被其他空间使用。
spaces-editor-key-folder-exists = 已存在使用此键的工作文件夹。
spaces-editor-icon = 图标：
spaces-editor-color = 颜色：

spaces-delete-last = 无法删除最后一个空间
spaces-delete-title = 要删除“{ $name }”吗？
spaces-delete-description = 此空间的标签页将被关闭，运行中的终端将退出，对话和配方将被删除。配置文件“{ $profile }”也将连同其 Cookie、网站数据、历史记录和书签一起删除。工作文件夹会保留。此操作无法撤销。
spaces-delete-description-keep-data = 此空间的标签页将被关闭，运行中的终端将退出，对话和配方将被删除。Cookie、网站数据、历史记录和书签由其他空间共享，因此会保留。工作文件夹会保留。此操作无法撤销。
spaces-delete = 删除

spaces-icon-person = 人物
spaces-icon-briefcase = 公文包
spaces-icon-house = 房子
spaces-icon-book = 书本
spaces-icon-graduationcap = 学校
spaces-icon-hammer = 锤子
spaces-icon-paintbrush = 画笔
spaces-icon-flask = 烧瓶
spaces-icon-cart = 购物车
spaces-icon-airplane = 飞机
spaces-icon-gamecontroller = 游戏
spaces-icon-music-note = 音乐
spaces-icon-heart = 心形
spaces-icon-star = 星形

spaces-color-blue = 蓝色
spaces-color-purple = 紫色
spaces-color-pink = 粉色
spaces-color-red = 红色
spaces-color-orange = 橙色
spaces-color-yellow = 黄色
spaces-color-green = 绿色
spaces-color-teal = 蓝绿色
spaces-color-gray = 灰色
spaces-show-working-folder = 在访达中显示工作文件夹
spaces-working-folder-failed = 无法创建工作文件夹
spaces-key-change-failed = 无法更改键
spaces-key-change-folder-exists = { $path } 处已存在项目，因此未重命名工作文件夹。键未更改。
spaces-key-change-move-failed = 无法重命名工作文件夹，因此键未更改：{ $error }
spaces-key-change-save-failed = 无法保存更改，因此已将工作文件夹恢复原样，键未更改：{ $error }
spaces-key-change-restore-failed = 无法保存更改，也无法将工作文件夹恢复原样。工作文件夹现在位于 { $path }。（{ $error }）
spaces-space-in-profile = { $space }（{ $profile }）
spaces-profile-label = 配置文件：
spaces-new-profile = 新建配置文件
spaces-profile-name-label = 配置文件名称：
spaces-profile-key-label = 配置文件的键：
spaces-profile-name-placeholder = 工作
spaces-profile-key-note =
    可使用小写字母、数字、- 和 _。
    用于存放其空间工作文件夹的文件夹（~/.noctis/…），以及 NOCTIS_CONNECT_SPACE 的前半部分。
spaces-profile-key-taken = 此键已被其他配置文件使用。
spaces-profile-key-folder-exists = ~/.noctis 中已有使用此键的文件夹。
spaces-profile-edit-title = 编辑配置文件
spaces-profile-editor-description = 此配置文件中的空间：{ $spaces }。它们共享登录状态（Cookie）、历史记录和书签。
spaces-edit-profile-menu = 编辑配置文件…
spaces-delete-profile-menu = 删除配置文件…
spaces-profile-delete-last = 无法删除最后一个配置文件
spaces-profile-delete-title = 要删除配置文件“{ $name }”吗？
spaces-profile-delete-description =
    { $count ->
       *[other] 空间 { $spaces } 将连同其标签页、对话和配方一起删除，运行中的终端将退出。
    }配置文件的 Cookie、网站数据、历史记录和书签也将删除。工作文件夹会保留。此操作无法撤销。
