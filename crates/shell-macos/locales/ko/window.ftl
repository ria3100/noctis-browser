window-toolbar-address = 주소
window-toolbar-navigation = 탭 보기/가리기, 뒤로, 앞으로, 다시 로드
window-toggle-tabs = 탭 보기 또는 가리기
window-back = 뒤로
window-forward = 앞으로
window-reload = 다시 로드
window-stop-loading = 로드 중단
window-agent = 에이전트
window-agent-open = 에이전트 열기
window-agent-close = 에이전트 닫기

window-new-tab = 새로운 탭
window-new-tab-label = 새로운 탭
window-new-window = 새로운 윈도우
window-history = 방문 기록
window-bookmarks = 책갈피
window-downloads = 다운로드
window-settings = 설정…
window-responsive-design-mode = 반응형 디자인 모드
window-show-web-inspector = 웹 속성 보기
window-terminal = 터미널
window-more = 더 보기
window-zoom = 확대/축소
window-zoom-out = 축소
window-zoom-in = 확대
window-full-screen = 전체 화면

window-address-placeholder = 검색 또는 웹 사이트 이름 입력
window-address-placeholder-private = 개인정보 보호 브라우징 — 검색 또는 웹 사이트 이름 입력
window-fill-password-help = 암호 채우기
window-fill-password-title = { $host }의 암호 채우기
window-fill-password-message = 사용자 이름 필드를 Control-클릭하고 자동 완성 › 암호…를 선택하면 암호 앱에 저장된 암호를 채울 수 있습니다.
window-fill-password = 채우기
window-fill-password-no-field = 이 페이지에는 채울 암호 필드가 없습니다.
window-reader-mode = 읽기 도우미
window-translate = 번역
window-ad-blocking = 광고 차단
window-add-bookmark = 책갈피 추가
window-secure-connection = 안전한 연결
window-translate-page = 페이지 번역
window-translating = 번역 중(클릭하여 원본 보기)
window-show-original = 원본 보기
window-blocker-off = { $domain }에서 차단하지 않음(클릭하여 차단)
window-blocker-on = { $domain }에서 광고 및 추적기 차단 중(클릭하여 중단)
window-popups-blocked = 이 페이지의 팝업을 차단함
window-popups-open = { $url } 열기
window-popups-always-allow = { $site }에서 팝업 항상 허용

# Inserted as { $what } into the site permission prompt, e.g. "example.com wants to use your camera".
window-permission-camera = 카메라
window-permission-microphone = 마이크
window-permission-camera-and-microphone = 카메라 및 마이크
window-permission-location = 사용자의 위치

# File name for a PDF export of a page without a title.
window-pdf-default-name = 페이지

window-open-link-in-new-tab = 새로운 탭에서 링크 열기
window-open-link-in-private-window = 개인정보 보호 윈도우에서 링크 열기
window-open-image-in-new-tab = 새로운 탭에서 이미지 열기

window-find-placeholder = 페이지에서 찾기
window-find-previous = 이전 찾기(⇧⌘G)
window-find-next = 다음 찾기(⌘G)
window-find-close = 닫기(Esc)

window-search = 검색
window-palette-placeholder = 탭, 명령, 책갈피, 방문 기록 검색
window-palette-open-hint = ↩ 새로운 탭   ⇧↩ 이 탭   ⌥↩ Split View   ⌘↩ 미리보기
window-palette-private = 개인정보 보호
window-palette-tab = 탭 · { $space }
window-palette-search = { $engine }에서 ‘{ $query }’ 검색
window-palette-open = { $url } 열기
window-palette-ask =
    { $known ->
        [yes] 이 페이지에 대해 { $agent }에게 묻기: { $query }
       *[no] 이 페이지에 대해 에이전트에게 묻기: { $query }
    }
window-palette-terminal = 새 터미널에서 “{ $command }” 실행

window-new-tab-page-placeholder = { $engine }(으)로 검색 또는 URL 입력
window-new-tab-page-add-shortcut = 바로가기 추가
window-new-tab-page-edit-shortcut = 바로가기 편집
window-new-tab-page-edit-shortcut-menu = 바로가기 편집…
window-new-tab-page-delete = 삭제
window-new-tab-page-done = 완료
window-new-tab-page-cancel = 취소
window-new-tab-page-name = 이름

window-ai-summarize-page =
    { $known ->
        [yes] { $agent }(으)로 이 페이지 요약
       *[no] 에이전트로 이 페이지 요약
    }
window-ai-ask-about-page =
    { $known ->
        [yes] 이 페이지에 대해 { $agent }에게 묻기
       *[no] 이 페이지에 대해 에이전트에게 묻기
    }
window-ai-explain-selection-inline = 여기에서 선택 항목 설명
window-ai-explain-selection =
    { $known ->
        [yes] { $agent }에게 선택 항목 설명 요청
       *[no] 에이전트에게 선택 항목 설명 요청
    }
# Sent to the agent as the user's message, followed by the quoted selection.
window-ai-explain-selection-prompt = 이 페이지의 다음 부분을 설명해 주세요.

window-peek-open-in-tab = 탭에서 열기
window-peek-close = 미리보기 닫기
window-peek-close-tooltip = 미리보기 닫기(Esc)
window-peek-link = 링크 미리보기

# Device name in the responsive design mode menu, e.g. "iPad Air 11-inch".
window-responsive-device-size = { $model } { $inches }형
window-responsive-rotate = 회전
window-responsive-scale = 화면 배율(devicePixelRatio)
window-responsive-iphone-user-agent = iPhone 사용자 에이전트
window-responsive-done = 완료
window-responsive-custom = 사용자 설정

window-theme-system = 시스템 설정과 일치
window-theme-light = 라이트
window-theme-dark = 다크
window-translation-engine-system = macOS 번역(온디바이스)
window-translation-engine-claude = Claude Code
window-translation-engine-agy = Antigravity

window-split-divider = Split View 너비
window-split-view = Split View
window-split-stop = Split View 종료
window-split-with-current = 현재 탭과 Split View
window-tab-reload = 다시 로드
window-tab-duplicate = 탭 복제
window-tab-copy-url = URL 복사
window-tab-add-bookmark = 책갈피 추가
window-tab-remove-bookmark = 책갈피 제거
window-sleep-tab = 탭 잠자기
window-close-tab = 탭 닫기
window-agent-approval-title = 에이전트 확인
window-agent-approval-site = { $agent }이(가) { $site }에서 ‘{ $action }’을(를) 하려고 합니다
window-agent-approval-risk = { $agent }이(가) 다음 동작을 하려고 합니다: { $reason }
window-find-case-sensitive = 대소문자 구분
window-copied-page-url = 페이지 URL을 복사했습니다
window-copied-markdown-link = Markdown 링크를 복사했습니다
screenshot-select-hint = 드래그하여 영역을 선택하십시오. 취소하려면 Esc를 누르십시오.
screenshot-saved = 스크린샷을 복사하고 { $folder }에 저장했습니다
screenshot-copied = 스크린샷을 복사했습니다
screenshot-failed = 스크린샷을 찍을 수 없습니다
# File name of a screenshot; date and time come as 2026-12-19 and 16.40.12.
screenshot-file-name = 스크린샷 { $date } { $time }
