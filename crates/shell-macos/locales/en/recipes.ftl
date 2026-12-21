recipes-heading = Recipes
recipes-add = Add a recipe
recipes-add-description = Saves a request, space and agent so you can run them again at any time. Recipes can also run at a set time (only while Noctis is running). You can also create one with “Make Recipe from Conversation…” in the “…” menu of the agent column.
recipes-add-button = Add…
recipes-run = Run
recipes-run-ask = Run…
recipes-edit = Edit…
recipes-delete = Delete
recipes-delete-ask = Delete…
recipes-delete-title = Delete “{ $name }”?
recipes-delete-message = Scheduled runs of this recipe stop too.
recipes-space-removed = (Deleted space)
recipes-summary = { $space } · { $agent }
recipes-summary-scheduled = { $space } · { $agent } · { $schedule }

recipes-schedule-never = Never
recipes-schedule-daily = Daily
recipes-schedule-weekly = Weekly
recipes-schedule-every =
    { $hours ->
        [one] Every hour
       *[other] Every { $hours } hours
    }
recipes-schedule-daily-at = Daily at { $time }
recipes-schedule-weekly-at = Every { $weekday } at { $time }
recipes-hour = { $hour } h
recipes-minute = { $minute } min

recipes-add-title = Add Recipe
recipes-add-confirm = Add
recipes-edit-title = Edit Recipe
recipes-save = Save
recipes-from-conversation-title = Save Conversation as Recipe
recipes-cancel = Cancel
# {{name}} and {{name=default}} are syntax the user types; keep them as is.
recipes-editor-message = Write {"{{"}name{"}}"} or {"{{"}name=default{"}}"} in the request to be asked for a value when the recipe runs (scheduled runs use the default). Weekday and time are used when the schedule is Daily or Weekly.
recipes-name-placeholder = Morning news summary
recipes-prompt-placeholder = Find 5 of today’s news stories about {"{{"}topic=Rust{"}}"} and summarize the key points.
recipes-field-name = Name:
recipes-field-prompt = Request:
recipes-field-space = Space:
recipes-field-agent = Agent:
recipes-field-schedule = Repeat:
recipes-field-weekday = Weekday:
recipes-field-time = Time:

recipes-variables-title = Run Recipe “{ $name }”
recipes-variables-message = Enter the values to put into the request.
recipes-variable-label = { $name }:

recipes-notification-title = Recipe “{ $name }”
recipes-notification-approval = Waiting for you to approve an action. Click to open the conversation.
recipes-notification-unconfirmed = Stopped because the action was not confirmed within an hour. Click to open the conversation.
recipes-notification-finished = Recipe “{ $name }” finished
recipes-notification-open = Click to open the conversation.

recipes-menu-none = No Recipes
recipes-menu-manage = Manage Recipes…
recipes-run-failed = Can’t run the recipe
recipes-run-failed-message = The recipe’s space was not found, or the agent could not be started.
