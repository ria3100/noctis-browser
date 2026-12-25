
spaces-new-tab-in-named-space = ‘{ $name }’에서 새로운 탭 열기
spaces-new-tab-row = 새로운 탭
# VoiceOver label of a space heading; pressing it makes the space current.
spaces-header-accessibility = { $name }, 스페이스
spaces-profile-name-accessibility = { $name }, 프로필
spaces-collapse = ‘{ $name }’ 접기
spaces-expand = ‘{ $name }’ 펼치기
spaces-strip = 스페이스
spaces-strip-profile = { $profile }({ $spaces })
spaces-strip-item =
    { $mark ->
        [busy] { $name }, 작업 중
        [attention] { $name }, 확인 필요
        [unread] { $name }, 읽지 않은 알림
       *[none] { $name }
    }
spaces-new-title = 새로운 스페이스
spaces-create = 생성
spaces-edit-title = 스페이스 편집
spaces-save = 저장
spaces-cancel = 취소
spaces-editor-description = 같은 프로필의 스페이스는 로그인 상태(쿠키), 방문 기록, 책갈피를 공유합니다.
spaces-editor-name = 이름:
spaces-editor-name-placeholder = 업무
spaces-editor-key = 키:
spaces-editor-new-tab-agent = 새로운 탭의 에이전트:
spaces-new-tab-default =
    { $setting ->
        [open] 기본 (열기)
       *[dont-open] 기본 (열지 않음)
    }
spaces-new-tab-open = 열기
spaces-new-tab-dont-open = 열지 않음
spaces-editor-key-note =
    영문 소문자, 숫자, -, _를 사용할 수 있습니다.
    작업 폴더(~/.noctis/…)와, 프로필 키와 함께 외부 에이전트의 NOCTIS_CONNECT_SPACE(프로필/스페이스)에 사용됩니다.
spaces-editor-key-taken = 다른 스페이스에서 이미 사용 중인 키입니다.
spaces-editor-key-folder-exists = 이 키의 작업 폴더가 이미 있습니다.
spaces-key-invalid = 영문 소문자, 숫자, - 및 _만 사용할 수 있습니다.
spaces-key-leading-dash = 키는 -로 시작할 수 없습니다.
spaces-key-too-long = 키는 최대 { $max }자까지 사용할 수 있습니다.
spaces-space-key-help = 스페이스 키 도움말
spaces-profile-key-help = 프로필 키 도움말

spaces-delete-last = 마지막 스페이스는 삭제할 수 없습니다
spaces-delete-title = ‘{ $name }’을(를) 삭제하겠습니까?
spaces-delete-description = 이 스페이스의 탭이 닫히고, 실행 중인 터미널이 종료되며, 대화와 레시피가 삭제됩니다. 프로필 ‘{ $profile }’도 쿠키, 사이트 데이터, 방문 기록, 책갈피와 함께 삭제됩니다. 작업 폴더는 유지됩니다. 이 작업은 실행 취소할 수 없습니다.
spaces-delete-description-keep-data = 이 스페이스의 탭이 닫히고, 실행 중인 터미널이 종료되며, 대화와 레시피가 삭제됩니다. 쿠키, 사이트 데이터, 방문 기록, 책갈피는 다른 스페이스와 공유하므로 유지됩니다. 작업 폴더는 유지됩니다. 이 작업은 실행 취소할 수 없습니다.
spaces-delete = 삭제
spaces-delete-changed-title = ‘{ $name }’을(를) 삭제하지 않았습니다
spaces-delete-changed-message = 결정하는 동안 내용이 변경되었습니다. 다시 삭제를 선택하면 현재 내용을 확인할 수 있습니다.

spaces-show-working-folder = Finder에서 작업 폴더 보기
spaces-profile-menu = 프로필
spaces-working-folder-failed = 작업 폴더를 만들 수 없습니다
spaces-key-change-failed = 키를 변경할 수 없습니다
spaces-key-change-folder-exists = { $path }에 이미 항목이 있어 작업 폴더의 이름을 바꾸지 않았습니다. 키는 변경되지 않았습니다.
spaces-key-change-move-failed = 작업 폴더의 이름을 바꿀 수 없어 키를 변경하지 않았습니다: { $error }
spaces-key-change-save-failed = 변경 사항을 저장할 수 없어 작업 폴더를 되돌렸고 키는 변경하지 않았습니다: { $error }
spaces-key-change-restore-failed = 변경 사항을 저장할 수 없고 작업 폴더도 되돌릴 수 없었습니다. 작업 폴더는 현재 { $path }에 있습니다. ({ $error })
spaces-space-in-profile = { $space }({ $profile })
spaces-profile-label = 프로필:
spaces-new-profile = 새로운 프로필
spaces-profile-name-label = 프로필 이름:
spaces-profile-key-label = 프로필 키:
spaces-profile-name-placeholder = 업무
spaces-profile-key-note =
    영문 소문자, 숫자, -, _를 사용할 수 있습니다.
    스페이스의 작업 폴더를 모아 두는 폴더(~/.noctis/…)와 NOCTIS_CONNECT_SPACE의 앞부분에 사용됩니다.
spaces-profile-key-taken = 다른 프로필이 이미 이 키를 사용하고 있습니다.
spaces-profile-key-folder-exists = ~/.noctis에 이 키의 폴더가 이미 있습니다.
spaces-profile-edit-title = 프로필 편집
spaces-profile-editor-description = 이 프로필의 스페이스: { $spaces }. 로그인 상태(쿠키), 방문 기록, 책갈피를 공유합니다.
spaces-profile-delete-last = 마지막 프로필은 삭제할 수 없습니다
spaces-profile-delete-title = 프로필 ‘{ $name }’을(를) 삭제하겠습니까?
spaces-profile-delete-description =
    { $count ->
       *[other] 스페이스 { $spaces }이(가) 탭, 대화, 레시피와 함께 삭제되고 실행 중인 터미널이 종료됩니다.
    } 프로필의 쿠키, 사이트 데이터, 방문 기록, 책갈피도 삭제됩니다. 작업 폴더는 유지됩니다. 이 작업은 실행 취소할 수 없습니다.
