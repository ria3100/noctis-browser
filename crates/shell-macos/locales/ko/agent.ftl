agent-external = 외부 에이전트
agent-cancel = 취소
agent-list-separator = {", "}
agent-not-found = { $agent }({ $program })을(를) 찾을 수 없습니다. 설치하고 로그인한 다음 다시 보내십시오.
agent-summarize-prompt = 이 페이지를 요약해 주세요.

agent-chat-picker = 에이전트
agent-chat-new = 새로운 에이전트
agent-chat-more = 더 보기
agent-chat-hidden-tabs = 가려진 탭
agent-chat-hidden-tabs-header = 가려진 탭 { $count }개
agent-chat-show-hidden-tab = 사이드바에 표시
agent-chat-width = 에이전트 너비
agent-chat-message = 메시지
agent-chat-message-placeholder = 메시지
agent-chat-external-placeholder = 외부 에이전트에서 지시하십시오
agent-chat-send = 보내기
agent-chat-send-tooltip = 보내기(Enter)
agent-chat-stop = 중단
agent-chat-attach = 탭 첨부
agent-chat-attach-none = 첨부할 탭 없음
agent-chat-detach = 첨부 제거
agent-chat-detach-tooltip = { $title }(클릭하여 제거)
agent-chat-compare-header = 현재 탭과 비교할 탭
agent-chat-compare-none = 비교할 탭 없음
agent-chat-external-session = 외부 에이전트 연결
agent-chat-connect-external = 외부 에이전트에서 연결…
agent-chat-subtitle-model = { $agent } · { $model }
agent-chat-copy-command = 연결 명령어 복사(Claude Code)
agent-chat-copy-config = 연결 설정 복사(MCP JSON)
agent-chat-model = 모델
agent-chat-effort = 사고 수준
agent-chat-effort-low = 낮음
agent-chat-effort-medium = 중간
agent-chat-effort-high = 높음
agent-chat-default-choice = 기본값
agent-chat-delegate = 브라우저 조작을 Haiku에 맡기기
agent-chat-delegate-tooltip = 대화는 선택한 모델로 계속하고, 페이지 조작은 Haiku 하위 에이전트에 맡깁니다
agent-chat-save-recipe = 대화로 레시피 만들기…
agent-chat-auto-approve = 페이지 조작 확인 안 함
agent-chat-clear = 대화 지우기(/clear)
agent-chat-delete = 에이전트 삭제
agent-chat-external-intro =
    Noctis 외부에서 실행되는 에이전트(Claude Code CLI 등)가 ‘{ $space }’의 탭을 읽고 조작할 수 있게 합니다. 다른 스페이스는 건드리지 않습니다.

    오른쪽 상단의 ‘…’에서 연결 명령어나 설정을 복사한 다음, 터미널에서 실행하거나 MCP 클라이언트 설정에 붙여넣으십시오. Noctis가 열려 있는 동안에만 연결할 수 있습니다. 조작 확인과 기록은 이 에이전트에 표시됩니다. 연결을 중단하려면 이 에이전트를 삭제하십시오.
agent-chat-intro = { $agent }은(는) ‘{ $space }’의 탭을 읽고 조작할 수 있습니다. 다른 스페이스는 건드리지 않습니다.
agent-chat-start = 메시지를 보내면 이 스페이스에서 Claude Code 에이전트가 시작됩니다. 오른쪽 상단의 버튼으로 에이전트를 선택할 수도 있습니다.
agent-chat-typing = 응답 대기 중
agent-chat-prompt-settings = 빠른 프롬프트 편집

agent-notice-denied = Noctis가 { $tool }을(를) 거부했습니다(브라우저 외부 조작은 허용되지 않음)
agent-notice-interrupted = 에이전트가 조작 중인 탭을 직접 사용하여 에이전트를 중단했습니다. 계속하려면 메시지를 보내십시오.

agent-approval-once = { $agent }이(가) 다음 작업을 하려고 합니다. 확인한 후 허용하십시오.
agent-approval-reason-label = 이유
agent-approval-site = { $agent }이(가) 이 사이트에서 ‘{ $action }’을(를) 사용하려고 합니다
# Subject of the confirmations above when the agent's name is unknown.
agent-name-unknown = 에이전트
agent-approval-allow-once = 한 번 허용
agent-approval-allow-site = 이 사이트에서 허용
agent-approval-read-in-column = 에이전트 열에서 읽기
agent-approval-allowed-once = 허용됨(이번 한 번만)
agent-approval-allowed-site = 허용됨(사이트 권한에서 취소 가능)
agent-approval-deny = 허용 안 함
agent-approval-denied = 허용 안 됨
agent-approval-show-tab = 탭 보기

agent-risk-password-input = 암호 필드에 입력
agent-risk-card-input = 카드 정보 입력
agent-risk-password-form = 암호가 포함된 양식 제출
agent-risk-card-form = 카드 정보가 포함된 양식 제출
agent-risk-form = ‘{ $label }’ 양식 제출(구매나 삭제처럼 되돌릴 수 없을 수 있음)
agent-risk-button = ‘{ $label }’ 누르기(구매나 삭제처럼 되돌릴 수 없을 수 있음)
agent-risk-frame = 삽입된 프레임 안에서 클릭하거나 Return 키 누르기(내용을 확인할 수 없음)
agent-risk-fetch = 쿠키와 함께 { $method } 요청 보내기({ $url })
agent-risk-fetch-body = 내용({ $length }자):
agent-risk-fetch-headers = 에이전트가 추가한 헤더({ $count }개):
agent-risk-fetch-redirect = 이 요청의 리디렉션 따라가기(어디로 이어지는지 미리 알 수 없음)
agent-risk-upload = 작업 폴더의 파일을 페이지에 전달({ $files })
agent-risk-recipient = 받는 곳: { $origin }
agent-risk-in-frame = { $page }에 삽입된 { $frame }의 프레임 안
agent-risk-devtools = 웹 속성 명령 { $method } 실행(쿠키와 저장된 데이터를 읽고 쓰거나, 스크립트를 실행하거나, 요청을 가로챌 수 있음)
agent-risk-devtools-params = 매개변수({ $length }자):
agent-risk-script = 쿠키와 저장된 데이터를 읽거나, 다른 사이트와 통신하거나, 버튼을 누르고 양식을 제출할 수 있는 스크립트 실행
agent-risk-script-first = { $site }에서 스크립트 실행(허용하면 이 대화에서는 항상 확인하는 스크립트를 제외하고 이 사이트의 스크립트를 묻지 않고 계속 실행할 수 있음)
agent-risk-dialog-confirm = 페이지의 질문 “{ $message }”에 확인으로 답하기
agent-risk-dialog-prompt = 페이지의 입력 요청 “{ $message }”에 “{ $text }” 입력 후 확인으로 답하기
agent-risk-script-code = 스크립트({ $length }자):
agent-risk-network-mock = { $url }와(과) 일치하는 URL의 요청 또는 응답 변경(이 탭에서 방문하는 모든 사이트에 적용됨)
agent-risk-mock-only-method = { $method } 요청만
agent-risk-mock-only-body = 본문이 { $pattern }와(과) 일치하는 요청만
agent-risk-mock-response-stage = 서버가 응답한 후 실제 응답을 교체
agent-risk-mock-fail = 네트워크 오류로 실패시킴({ $error })
agent-risk-mock-status = 상태 { $status }(으)로 응답
agent-risk-mock-content-type = 콘텐츠 유형: { $kind }
agent-risk-mock-response-headers = 응답 헤더:
agent-risk-mock-response-body = 응답 본문(페이지는 사이트가 보낸 것으로 받음):
agent-risk-mock-file = 작업 폴더의 { $path } 내용으로 응답(페이지가 그 내용을 받음)
agent-risk-mock-redirect = 대신 { $url }(으)로 보내기
agent-risk-mock-method = 메서드를 { $method }(으)로 변경
agent-risk-mock-headers = 다음 요청 헤더 설정:
agent-risk-mock-body = 요청 본문을 다음으로 교체:
agent-risk-extra-headers = 이 탭에서 방문하는 모든 사이트의 모든 요청에 다음 헤더 추가(제거할 때까지):
agent-upload-screenshot = 마지막 스크린샷(“{ $title }”, { $url })
agent-risk-upload-screenshot = { $source }을(를) { $name }(으)로 페이지에 전달
agent-risk-init-script = 지금부터 이 탭에서 여는 모든 페이지와 사이트에서 페이지의 스크립트보다 먼저 이 스크립트 실행(제거할 때까지)
agent-risk-text-replace = 이 페이지와 지금부터 이 탭에서 여는 모든 페이지의 텍스트 바꾸기(중지할 때까지):
agent-risk-text-replace-pair = “{ $from }” → “{ $to }”
agent-risk-file-page = 이 Mac의 파일({ $url })에서의 작업(사이트 권한이 적용되지 않음)
agent-risk-file-read = 이 Mac의 파일({ $url }) 읽기(사이트 권한이 적용되지 않음)
agent-risk-file-frames = 이 페이지의 프레임에 표시된 파일 { $count }개도 포함:
agent-risk-frames-unchecked = 이 페이지의 프레임을 모두 확인하지 못해 다른 파일도 표시되어 있을 수 있음
agent-risk-unknown-page = 사이트가 없는 페이지({ $url })에서의 작업(사이트 권한이 적용되지 않음)
agent-risk-cookies-read = { $site }의 쿠키 읽기(로그인 쿠키 포함)
agent-risk-cookies-change = { $site }의 쿠키 변경
agent-risk-heap-snapshot = 페이지의 메모리 스냅샷을 작업 폴더에 저장(페이지 데이터가 포함될 수 있음)

agent-tool-list-tabs = 탭 목록 보기
agent-tool-page-snapshot = 페이지 구조 읽기
agent-tool-page-text = 페이지 텍스트 읽기
agent-tool-page-selection = 선택한 텍스트 읽기
agent-tool-page-screenshot = 스크린샷 찍기
agent-tool-search-history = 방문 기록 검색
agent-tool-list-bookmarks = 책갈피 보기
agent-tool-click = 클릭
agent-tool-type = 입력
agent-tool-press-key = 키 누르기
agent-tool-select-option = 선택
agent-tool-scroll = 스크롤
agent-tool-wait-for = 대기
agent-tool-navigate = 페이지 열기
agent-tool-back = 뒤로 이동
agent-tool-forward = 앞으로 이동
agent-tool-reload = 다시 로드
agent-tool-open-tab = 탭 열기
agent-tool-close-tab = 탭 닫기
agent-tool-fetch = 사이트에 요청 보내기
agent-tool-upload-file = 파일 전달
agent-tool-batch = 여러 작업 실행
agent-tool-devtools-command = 웹 속성 명령
agent-tool-network-mock = 네트워크 요청 모의 응답
agent-tool-har-export = 네트워크 트래픽을 HAR로 저장
agent-tool-emulate = 기기 에뮬레이션
agent-tool-hover = 포인터 올리기
agent-tool-drag = 드래그
agent-tool-upload-image = 이미지 전달
agent-tool-network-response = 네트워크 세부 정보 읽기
agent-tool-devtools-events = 웹 속성 이벤트 읽기
agent-tool-performance = 성능 측정
agent-tool-cookies = 쿠키 사용
agent-tool-run = 프로그램 실행
agent-tool-flow-start = 흐름 기록 시작
agent-tool-flow-save = 흐름 저장
agent-tool-flow-list = 흐름 목록 보기
agent-tool-flow-run = 흐름 실행
agent-tool-gif-creator = GIF로 녹화
agent-tool-browser-config = 브라우저 설정 보기
agent-tool-delegate = Haiku에 조작 맡기기

agent-prompts = 빠른 프롬프트
agent-prompts-row-description = { $text }({ $target }, { $delivery })
agent-prompts-add = 프롬프트 추가
agent-prompts-add-description = 이름, 프롬프트, 함께 전달할 탭, 보내는 방법을 선택하면 버튼이 추가됩니다.
agent-prompts-add-button = 추가…
agent-prompts-move-up = 위로 이동
agent-prompts-move-down = 아래로 이동
agent-prompts-edit-button = 편집…
agent-prompts-delete = 삭제
agent-prompts-delete-ask = 삭제…
agent-prompts-delete-title = ‘{ $name }’을(를) 삭제하시겠습니까?
agent-prompts-delete-message = 에이전트 열에서 이 버튼이 사라집니다.
agent-prompts-add-title = 프롬프트 추가
agent-prompts-add-confirm = 추가
agent-prompts-edit-title = 프롬프트 편집
agent-prompts-save = 저장
agent-prompts-editor-message = 버튼을 클릭하면 대상 탭과 함께 프롬프트가 에이전트에 전달됩니다.
agent-prompts-name-label = 이름:
agent-prompts-text-label = 프롬프트:
agent-prompts-target-label = 탭:
agent-prompts-delivery-label = 동작:
agent-prompts-name-placeholder = 탭 비교
agent-prompts-text-placeholder = 첨부한 두 페이지를 비교하고 차이점을 표로 정리해 주세요.

agent-prompt-target-page = 현재 페이지
agent-prompt-target-page-and-other = 현재 페이지와 다른 탭 하나
agent-prompt-target-space-tabs = 스페이스의 모든 탭
agent-prompt-target-none = 없음
agent-prompt-delivery-send = 바로 보내기
agent-prompt-delivery-insert = 메시지 필드에 넣기

# Default quick prompts, created in the UI language. The texts ask for the answer in this language.
agent-prompt-default-summarize-name = 이 페이지 요약
agent-prompt-default-summarize-text = 이 페이지의 핵심 내용을 3~5줄로 요약해 주세요. 페이지가 한국어가 아니더라도 요약은 한국어로 작성해 주세요.
agent-prompt-default-explain-name = 쉽게 설명
agent-prompt-default-explain-text = 배경지식이 없는 사람도 이해할 수 있도록 이 페이지의 내용을 한국어로 설명해 주세요. 전문 용어는 풀어서 설명해 주세요.
agent-prompt-default-compare-name = 탭 비교
agent-prompt-default-compare-text = 첨부한 두 페이지를 비교하고 공통점과 차이점을 한국어로 표에 정리해 주세요.

agent-clients = 외부 에이전트
agent-clients-allow-connections = 에이전트 연결 허용
agent-clients-allow-connections-description = 끄면 외부 에이전트가 연결할 수 없습니다(터미널의 에이전트, 아래에 등록한 프로그램, 복사한 연결 설정을 사용하는 에이전트). 에이전트 열에서 대화하는 에이전트에는 영향이 없습니다.
agent-clients-allow-connections-note = 끄면 외부 에이전트가 연결할 수 없습니다. 에이전트 열의 에이전트에는 영향이 없습니다.
agent-clients-default-space = 외부 에이전트 연결 스페이스
agent-clients-default-space-description = 외부 에이전트는 환경 변수로 다른 스페이스를 지정하지 않는 한(아래 참조) 이 스페이스에 연결됩니다. 아직 선택하지 않았다면 첫 연결 확인에서 선택하거나 에이전트용 스페이스를 만들 수 있습니다. 연결 허용은 프로그램과 스페이스마다 한 번 묻습니다.
agent-clients-connect-space = 프로젝트별 연결 스페이스
agent-clients-connect-space-description = 프로젝트마다 다른 스페이스에 연결하려면 에이전트의 환경 변수로 지정합니다.
agent-clients-create-on-connect = { $space } - 연결 시 생성
agent-clients-registered = { $file }에 등록되어 있습니다.
agent-clients-registered-status = 등록됨
agent-clients-unregister = 등록 해제
agent-clients-registered-elsewhere = 다른 위치의 Noctis가 { $file }에 등록되어 있습니다.
agent-clients-reregister = 다시 등록…
agent-clients-not-registered = { $file }에 Noctis를 등록합니다.
agent-clients-register = 등록…
agent-clients-test-build = 테스트 빌드에서는 사용할 수 없으므로 에이전트 설정이 바뀌지 않습니다.
agent-clients-unknown-space = 알 수 없는 스페이스
agent-clients-approved = { $name }({ $space })
agent-clients-revoke = 철회…
agent-clients-change-failed = { $client }의 설정을 변경할 수 없습니다
agent-clients-registered-title = Noctis가 { $client }에 등록되었습니다
agent-clients-registered-message = 사용하려면 { $client }을(를) 다시 시작하십시오. 이미 실행 중인 세션은 새로 추가한 MCP 서버를 불러오지 않습니다. 처음 연결할 때 연결을 허용할지와 연결할 스페이스를 묻습니다.
agent-clients-revoke-title = ‘{ $name }’의 연결 권한을 철회하겠습니까?
agent-clients-revoke-message = 연결되어 있으면 연결이 끊어집니다. 대화 기록은 유지됩니다. 다음에 연결할 때 다시 묻습니다.
agent-clients-more = 더 보기
agent-clients-show-content = 추가한 내용 보기…
agent-clients-show-in-finder = Finder에서 보기
agent-clients-confirm-title = { $client }에 Noctis를 등록하시겠습니까?
agent-clients-confirm-command = 다음 명령을 실행합니다:
agent-clients-confirm-file = { $file }에 다음 내용을 추가합니다:
agent-clients-content-title = { $client }에 추가한 내용
agent-clients-copy = 복사
agent-clients-close = 닫기
agent-clients-manual-command = 터미널에서 이 명령을 실행한 후 { $client }을(를) 다시 시작하십시오.
agent-clients-manual-file = { $file }에 이 내용을 직접 추가한 후(예: 기존 설정 객체 안) { $client }을(를) 다시 시작하십시오.

agent-client-connect-title = ‘{ $name }’이(가) Noctis에 연결하려고 합니다
agent-client-connect-message =
    { $path }

    허용하면 ‘{ $space }’ 스페이스의 탭을 읽고 조작할 수 있습니다(조작 확인은 계속 에이전트 열에 표시됨).
agent-client-connect-choose-message =
    { $path }

    허용하면 선택한 스페이스의 탭을 읽고 조작할 수 있습니다(조작 확인은 계속 에이전트 열에 표시됨).
agent-client-use-space = ‘{ $space }’ 사용
agent-client-create-space = 에이전트용 스페이스 만들기({ $space })
agent-client-create-space-note = 내 탭과 분리할 수 있습니다. 로그인 상태는 같은 프로필의 스페이스와 공유됩니다.
agent-client-space-failed-title = ‘{ $name }’을(를) 연결하지 못했습니다
agent-client-space-failed-message = 연결할 스페이스를 만들거나 저장하지 못했습니다. 다시 연결하면 다시 선택할 수 있습니다.
agent-client-changed-message = 선택하는 동안 프로그램이나 스페이스가 변경되었습니다. 다시 연결하면 다시 선택할 수 있습니다.
agent-client-create-connect-message =
    { $path }

    ‘{ $profile }’에 에이전트용 스페이스({ $space })를 만들어 연결합니다. 허용하면 해당 스페이스의 탭을 읽고 조작할 수 있습니다(조작 확인은 계속 에이전트 열에 표시됨). 로그인 상태는 ‘{ $profile }’의 다른 스페이스와 공유됩니다.
agent-client-create-allow = 만들고 허용
agent-client-allow = 허용
agent-client-deny = 허용 안 함
agent-client-bridge-missing = noctis-agent를 찾을 수 없습니다
agent-client-claude-missing = claude 명령어를 찾을 수 없습니다(Claude Code를 설치하십시오)
agent-client-home-missing = HOME이 설정되어 있지 않습니다
agent-client-unreadable = { $file }을(를) 읽을 수 없습니다(변경되지 않음)

agent-translate-no-translation = 응답에 번역이 없습니다
agent-translate-unreadable = 응답을 읽을 수 없습니다
agent-translate-program-missing = { $program }을(를) 찾을 수 없습니다
agent-translate-launch-failed = { $program }을(를) 실행할 수 없습니다: { $error }
agent-translate-failed = { $program } 실패: { $error }

agent-assistant-device-not-eligible = 이 Mac에서는 Apple Intelligence를 사용할 수 없습니다.
agent-assistant-not-enabled = Apple Intelligence가 꺼져 있습니다. 시스템 설정의 Apple Intelligence 및 Siri에서 켜십시오.
agent-assistant-not-ready = Apple Intelligence를 준비하고 있습니다. 나중에 다시 시도하십시오.
agent-assistant-unavailable = Apple Intelligence를 사용할 수 없습니다.

agent-explain-working = 설명하는 중…
agent-explain-continue = 에이전트에서 계속
agent-explain-unavailable =
    { $reason }
    ‘에이전트에서 계속’을 사용하여 오른쪽의 에이전트에게 설명을 요청하십시오.
agent-explain-failed = 설명할 수 없습니다. { $error }
# Replaces list markers in the explanation; include a trailing space if the language uses one.
agent-explain-bullet = •{" "}
agent-explain-chat-prompt =
    이 페이지의 다음 부분을 설명해 주세요.

    { $quote }
