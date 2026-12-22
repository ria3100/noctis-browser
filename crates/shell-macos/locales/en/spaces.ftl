spaces-personal = Personal
spaces-main = Main

spaces-new-tab = New Tab
spaces-new-space = New Space…
spaces-new-tab-in-named-space = Open a new tab in “{ $name }”
# VoiceOver label of a space heading; pressing it makes the space current.
spaces-header-accessibility = { $name }, space
spaces-collapse = Collapse “{ $name }”
spaces-expand = Expand “{ $name }”
spaces-strip = Spaces
# Tooltip and VoiceOver label of an icon in the row of spaces; $mark is attention, busy, unread or none.
# A profile's icon in the row of spaces: the profile's name and its spaces' names as a list.
spaces-strip-profile = { $profile } ({ $spaces })
spaces-strip-item =
    { $mark ->
        [busy] { $name }, working
        [attention] { $name }, needs attention
        [unread] { $name }, unread notifications
       *[none] { $name }
    }
spaces-edit-menu = Edit Space…
spaces-delete-menu = Delete Space…
spaces-run-recipe = Run Recipe

spaces-new-title = New Space
spaces-create = Create
spaces-edit-title = Edit Space
spaces-save = Save
spaces-cancel = Cancel
spaces-editor-description = Spaces in the same profile share sign-ins (cookies), history and bookmarks.
spaces-editor-name = Name:
spaces-editor-name-placeholder = Work
spaces-editor-key = Key:
spaces-editor-key-note =
    Lowercase letters, numbers, - and _.
    Used for the working folder (~/.noctis/…) and, with the profile key, for NOCTIS_CONNECT_SPACE (profile/space) of external agents.
spaces-editor-key-taken = Another space already uses this key.
spaces-editor-key-folder-exists = A working folder with this key already exists.
spaces-editor-icon = Icon:
spaces-editor-color = Color:

spaces-delete-last = The last space cannot be deleted
spaces-delete-title = Delete “{ $name }”?
spaces-delete-description = The tabs in this space are closed, its running terminals quit, and its conversations and recipes are deleted. The profile “{ $profile }” is deleted too, with its cookies, site data, history and bookmarks. The working folder is kept. This cannot be undone.
spaces-delete-description-keep-data = The tabs in this space are closed, its running terminals quit, and its conversations and recipes are deleted. Cookies, site data, history and bookmarks are kept, as other spaces share them. The working folder is kept. This cannot be undone.
spaces-delete = Delete

spaces-icon-person = Person
spaces-icon-briefcase = Briefcase
spaces-icon-house = House
spaces-icon-book = Book
spaces-icon-graduationcap = School
spaces-icon-hammer = Hammer
spaces-icon-paintbrush = Paintbrush
spaces-icon-flask = Flask
spaces-icon-cart = Cart
spaces-icon-airplane = Airplane
spaces-icon-gamecontroller = Game
spaces-icon-music-note = Music
spaces-icon-heart = Heart
spaces-icon-star = Star

spaces-color-blue = Blue
spaces-color-purple = Purple
spaces-color-pink = Pink
spaces-color-red = Red
spaces-color-orange = Orange
spaces-color-yellow = Yellow
spaces-color-green = Green
spaces-color-teal = Teal
spaces-color-gray = Gray
spaces-show-working-folder = Show Working Folder in Finder
spaces-working-folder-failed = The working folder could not be created
spaces-key-change-failed = The key could not be changed
spaces-key-change-folder-exists = Something already exists at { $path }, so the working folder was not renamed. The key was not changed.
spaces-key-change-move-failed = The working folder could not be renamed, so the key was not changed: { $error }
spaces-key-change-save-failed = The change could not be saved, so the working folder was put back and the key was not changed: { $error }
spaces-key-change-restore-failed = The change could not be saved, and the working folder could not be put back. It is now at { $path }. ({ $error })
spaces-space-in-profile = { $space } ({ $profile })
spaces-profile-label = Profile:
spaces-new-profile = New Profile
spaces-profile-name-label = Profile Name:
spaces-profile-key-label = Profile Key:
spaces-profile-name-placeholder = Work
spaces-profile-key-note =
    Lowercase letters, numbers, - and _.
    Names the folder holding its spaces’ working folders (~/.noctis/…) and starts NOCTIS_CONNECT_SPACE.
spaces-profile-key-taken = Another profile already uses this key.
spaces-profile-key-folder-exists = A folder with this key already exists in ~/.noctis.
spaces-profile-edit-title = Edit Profile
spaces-profile-editor-description = Spaces in this profile: { $spaces }. They share sign-ins (cookies), history and bookmarks.
spaces-edit-profile-menu = Edit Profile…
spaces-delete-profile-menu = Delete Profile…
spaces-profile-delete-last = The last profile cannot be deleted
spaces-profile-delete-title = Delete the profile “{ $name }”?
spaces-profile-delete-description =
    { $count ->
        [one] The space { $spaces } is deleted with its tabs, conversations and recipes, and its running terminals quit.
       *[other] The spaces { $spaces } are deleted with their tabs, conversations and recipes, and their running terminals quit.
    } The profile’s cookies, site data, history and bookmarks are deleted too. Working folders are kept. This cannot be undone.
