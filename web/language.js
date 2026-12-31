'use strict';
// Keys are the Simplified Chinese UI strings. Columns are English, Japanese and Korean.
const {tr, say, localAttr, language} = (() => {
 const messages = {
  "共享目录 · RustShare": ["Shared folders · RustShare","共有フォルダー · RustShare","공유 폴더 · RustShare"],
  "局域网共享": ["Local network","LAN 共有","로컬 네트워크"],
  "共享目录": ["Shared folders","共有フォルダー","공유 폴더"],
  "搜索目录": ["Search folders","フォルダーを検索","폴더 검색"],
  "刷新目录": ["Refresh folders","フォルダーを更新","폴더 새로 고침"],
  "共享目录列表": ["Shared folder list","共有フォルダー一覧","공유 폴더 목록"],
  "按名称排序": ["Sort by name","名前で並べ替え","이름순 정렬"],
  "目录名称": ["Folder name","フォルダー名","폴더 이름"],
  "访问权限": ["Access","アクセス権","접근 권한"],
  "有效期": ["Expires","有効期限","유효 기간"],
  "正在获取共享目录…": ["Loading folders…","読み込み中…","공유 폴더 불러오는 중…"],
  "RustShare · 文件通过本地网络直接传输": ["RustShare · Files transfer directly over your local network","RustShare · LAN でファイルを直接転送","RustShare · 로컬 네트워크에서 직접 파일 전송"],
  "进入": ["Open","開く","열기"],
  "长期有效": ["No expiry","無期限","기한 없음"],
  "账号登录": ["Sign-in required","ログイン必須","로그인 필요"],
  "需要密码": ["Password required","パスワード必須","암호 필요"],
  "访客读写": ["Read/write","読み書き","읽기/쓰기"],
  "访客只读": ["Read only","読取専用","읽기 전용"],
  "没有匹配的目录，请换个关键词。": ["No matches. Try a different search.","該当するフォルダーがありません。別の語で検索してください。","일치하는 폴더가 없습니다. 다른 검색어를 입력하세요."],
  "暂无公开目录。如有单独的分享链接，请用链接访问。": ["No public folders. If you have a share link, open it directly.","公開フォルダーはありません。共有リンクがある場合はそちらからアクセスしてください。","공개 폴더가 없습니다. 공유 링크가 있다면 직접 열어 보세요."],
  "无法连接共享电脑，请检查网络后点击刷新。": ["Cannot reach the host. Check your network and refresh.","共有 PC に接続できません。接続を確認して更新してください。","공유 PC에 연결할 수 없습니다. 네트워크를 확인하고 새로 고침하세요."],
  "RustShare · 局域网共享": ["RustShare · Local file sharing","RustShare · LAN ファイル共有","RustShare · 로컬 파일 공유"],
  "返回共享首页": ["Back to shared folders","共有ホームへ戻る","공유 홈으로 돌아가기"],
  "共享首页": ["Home","ホーム","홈"],
  "用户登录": ["Sign in","ログイン","로그인"],
  "退出": ["Sign out","ログアウト","로그아웃"],
  "正在连接共享电脑…": ["Connecting to the host…","共有 PC に接続中…","공유 PC에 연결 중…"],
  "暂时无法访问": ["Share unavailable","アクセスできません","접근할 수 없습니다"],
  "重新连接": ["Reconnect","再接続","다시 연결"],
  "此分享需要密码": ["Password required","パスワードが必要です","암호가 필요합니다"],
  "请向分享人获取访问密码": ["Ask the owner for the password.","共有者にパスワードを確認してください。","공유자에게 암호를 요청하세요."],
  "用户名": ["Username","ユーザー名","사용자 이름"],
  "访问密码": ["Password","パスワード","접근 암호"],
  "查看分享": ["View files","共有を表示","공유 보기"],
  "返回文件列表": ["Back to files","ファイル一覧へ戻る","파일 목록으로"],
  "上传文件": ["Upload files","ファイル送信","파일 업로드"],
  "上传目录": ["Upload folder","フォルダー送信","폴더 업로드"],
  "新建文本": ["New text file","テキスト作成","텍스트 파일 생성"],
  "新建目录": ["New folder","フォルダー作成","새 폴더"],
  "上传到当前目录": ["Upload to this folder","このフォルダーにアップロード","현재 폴더에 업로드"],
  "关闭上传": ["Close uploads","アップロードを閉じる","업로드 닫기"],
  "文件按提交人分开保存，仅收集人可以查看。": ["Files are grouped by sender. Only the collector can view them.","ファイルは提出者別に保存され、収集者のみ閲覧できます。","파일은 제출자별로 저장되며 수집자만 볼 수 있습니다."],
  "提交人": ["Sender","提出者","제출자"],
  "填写姓名或约定的编号": ["Enter your name or assigned ID","名前または指定の番号","이름 또는 지정된 번호 입력"],
  "选择文件或拖到这里": ["Choose files or drop them here","ファイルを選択またはドロップ","파일을 선택하거나 여기로 끌어 놓으세요"],
  "开始上传": ["Start upload","アップロード開始","업로드 시작"],
  "搜索当前目录": ["Search this folder","このフォルダーを検索","현재 폴더 검색"],
  "搜索文件": ["Search files","ファイルを検索","파일 검색"],
  "文件排序": ["Sort files","ファイルの並べ替え","파일 정렬"],
  "按名称": ["Name","名前順","이름순"],
  "最新优先": ["Newest","新しい順","최신순"],
  "最大优先": ["Largest","大きい順","크기순"],
  "刷新": ["Refresh","更新","새로 고침"],
  "文件名": ["File name","ファイル名","파일 이름"],
  "大小": ["Size","サイズ","크기"],
  "修改时间": ["Modified","更新日時","수정한 날짜"],
  "操作": ["Actions","操作","작업"],
  "下载": ["Download","ダウンロード","다운로드"],
  "打包下载当前目录": ["Download folder as ZIP","ZIPで一括保存","현재 폴더 ZIP 다운로드"],
  "打包下载": ["Download ZIP","ZIPで保存","ZIP 다운로드"],
  "正在打包「{0}」…": ["Creating ZIP for “{0}”…","「{0}」をZIPに圧縮中…","‘{0}’ ZIP 파일 생성 중…"],
  "打包失败，请刷新后重试": ["Could not create the ZIP. Refresh and try again.","ZIPの作成に失敗しました。更新して再試行してください。","ZIP 파일을 만들 수 없습니다. 새로고침 후 다시 시도하세요."],
  "关闭": ["Close","閉じる","닫기"],
  "复制下载链接": ["Copy download link","ダウンロードリンクをコピー","다운로드 링크 복사"],
  "浏览器未能自动复制，请手动复制下方链接。": ["Automatic copying failed. Copy the selected link below.","自動コピーできませんでした。下のリンクをコピーしてください。","자동 복사하지 못했습니다. 아래 링크를 직접 복사하세요."],
  "下载链接": ["Download link","ダウンロードリンク","다운로드 링크"],
  "目录名": ["Folder name","フォルダー名","폴더 이름"],
  "文本内容": ["Text","本文","내용"],
  "创建": ["Create","作成","만들기"],
  "下载链接已复制": ["Download link copied","ダウンロードリンクをコピーしました","다운로드 링크가 복사되었습니다"],
  "请等待本次上传完成": ["Wait for this upload to finish.","アップロード完了までお待ちください。","업로드가 끝날 때까지 기다려 주세요."],
  "该目录无法访问，已返回首页": ["Folder unavailable. Returned to the root folder.","フォルダーにアクセスできないため、最上位に戻りました。","폴더에 접근할 수 없어 최상위 폴더로 돌아왔습니다."],
  "文件收集": ["File collection","ファイル収集","파일 수집"],
  "只读": ["Read only","読み取り専用","읽기 전용"],
  "读写": ["Read/write","読み書き","읽기/쓰기"],
  "{0} 到期": ["Expires {0}","{0} まで","{0} 만료"],
  "访客": ["Guest","ゲスト","게스트"],
  "提交文件": ["Submit files","ファイルを提出","파일 제출"],
  "上传到「{0}」": ["Upload to “{0}”","「{0}」にアップロード","‘{0}’에 업로드"],
  "支持多选，单个文件最大 {0}": ["Select multiple files, up to {0} each","複数選択可、1 ファイル {0} まで","여러 파일 선택 가능, 파일당 최대 {0}"],
  "文件不存在或已移动": ["The file was removed or moved.","ファイルが削除または移動されました。","파일이 삭제되었거나 이동되었습니다."],
  "请检查两台设备是否在同一网络，并确认电脑上的共享服务正在运行。": ["Check that both devices are on the same network and sharing is running.","両端末が同じネットワークに接続され、共有サービスが起動しているか確認してください。","두 기기가 같은 네트워크에 연결되어 있고 공유 서비스가 실행 중인지 확인하세요."],
  "返回上一级": ["Up one level","上へ","상위 폴더"],
  "全部文件": ["All files","すべてのファイル","모든 파일"],
  "文件夹": ["Folder","フォルダー","폴더"],
  "预览": ["Preview","プレビュー","미리 보기"],
  "打开": ["Open","開く","열기"],
  "没有匹配的文件": ["No matching files","該当するファイルはありません","일치하는 파일이 없습니다"],
  "这个目录暂时没有文件": ["This folder is empty","このフォルダーは空です","폴더가 비어 있습니다"],
  "正在读取 PDF…": ["Loading PDF…","PDF を読み込み中…","PDF 불러오는 중…"],
  "此 PDF 无法预览，请下载后查看。": ["Cannot preview this PDF. Download it to view it.","この PDF を表示できません。ダウンロードしてください。","이 PDF를 미리 볼 수 없습니다. 다운로드하여 확인하세요."],
  "上一页": ["Previous","前へ","이전"],
  "下一页": ["Next","次へ","다음"],
  "当前浏览器无法预览，请下载后查看。": ["Preview unavailable. Download the file to open it.","プレビューできません。ダウンロードして開いてください。","미리 볼 수 없습니다. 다운로드해서 열어 보세요."],
  "退出失败，请检查网络并重试": ["Could not sign out. Check your connection and retry.","ログアウトできません。接続を確認してください。","로그아웃 실패. 네트워크를 확인하고 다시 시도하세요."],
  "RustShare · 登录": ["RustShare · Sign in","RustShare · ログイン","RustShare · 로그인"],
  "验证并下载": ["Sign in and download","認証してダウンロード","인증 후 다운로드"],
  "访客访问": ["Guest access","ゲストアクセス","게스트 접근"],
  "输入分享人为此目录设置的用户名和密码": ["Enter the username and password for this folder.","このフォルダーのユーザー名とパスワードを入力してください。","이 폴더의 사용자 이름과 암호를 입력하세요."],
  "请输入分享人提供的访问密码": ["Enter the password from the owner.","共有者から受け取ったパスワードを入力してください。","공유자가 제공한 암호를 입력하세요."],
  "验证后将下载「{0}」": ["“{0}” will download after sign-in.","認証後に「{0}」をダウンロードします。","인증 후 ‘{0}’ 파일을 다운로드합니다."],
  "登录密码": ["Password","パスワード","로그인 암호"],
  "访客密码": ["Guest password","ゲストパスワード","게스트 암호"],
  "使用访客密码": ["Use guest password","ゲストパスワードを使う","게스트 암호 사용"],
  "使用账号登录": ["Use an account","アカウントでログイン","계정으로 로그인"],
  "请输入用户名": ["Enter a username.","ユーザー名を入力してください。","사용자 이름을 입력하세요."],
  "连接失败，请检查网络": ["Connection failed. Check your network.","接続できません。ネットワークを確認してください。","연결 실패. 네트워크를 확인하세요."],
  "保存到 {0}": ["Save to {0}","保存先 {0}","저장 위치 {0}"],
  "例如 会议记录.txt": ["e.g. Notes.txt","例: 議事録.txt","예: 회의록.txt"],
  "请输入目录名称": ["Enter a folder name","フォルダー名を入力","폴더 이름 입력"],
  "请输入名称": ["Enter a name.","名前を入力してください。","이름을 입력하세요."],
  "已创建 {0}": ["Created {0}","「{0}」を作成しました","‘{0}’ 생성 완료"],
  "超过上限": ["Too large","上限超過","용량 초과"],
  "正在上传…": ["Uploading…","アップロード中…","업로드 중…"],
  "上传 {0} 个文件": ["Upload ({0})","{0} 件を送信","파일 {0}개 업로드"],
  "上传中": ["Uploading","送信中","업로드 중"],
  "已保存": ["Saved","保存済み","저장됨"],
  "未上传": ["Failed","失敗","업로드 실패"],
  "连接中断，请检查网络后重试": ["Disconnected. Check your network and retry.","切断されました。接続を確認して再試行してください。","연결이 끊겼습니다. 네트워크를 확인하고 다시 시도하세요."],
  "请先填写提交人": ["Enter your name first.","提出者を入力してください。","제출자 이름을 먼저 입력하세요."],
  "上传完成，文件已保存到共享电脑": ["Upload complete. Files saved on the host.","アップロード完了。共有 PC に保存しました。","업로드가 완료되어 공유 PC에 저장했습니다."],
  "重试 {0} 个文件": ["Retry ({0})","{0} 件を再試行","파일 {0}개 다시 시도"],
  "分享已暂停、过期或被移除": ["This share is paused, expired or removed.","共有は停止、期限切れ、または削除されました。","공유가 중지, 만료 또는 삭제되었습니다."],
  "文件不存在，或无法访问此路径": ["File not found or path unavailable.","ファイルがないかパスにアクセスできません。","파일이 없거나 경로에 접근할 수 없습니다."],
  "此分享未开放该操作": ["This operation is not allowed.","この操作は許可されていません。","허용되지 않은 작업입니다."],
  "请输入访问密码": ["Enter the access password.","パスワードを入力してください。","접근 암호를 입력하세요."],
  "请求较多，请稍后再试": ["Server busy. Try again later.","混雑しています。しばらくして再試行してください。","요청이 많습니다. 잠시 후 다시 시도하세요."],
  "写入失败，请检查电脑磁盘空间和目录权限": ["Save failed. Check disk space and folder permissions on the host.","保存できません。共有 PC の空き容量と権限を確認してください。","저장 실패. 공유 PC의 디스크 공간과 폴더 권한을 확인하세요."],
  "尝试次数过多，请稍后重试": ["Too many attempts. Try again later.","試行回数が多すぎます。後で再試行してください。","시도 횟수가 너무 많습니다. 잠시 후 다시 시도하세요."],
  "用户名或密码不正确": ["Incorrect username or password.","ユーザー名またはパスワードが違います。","사용자 이름 또는 암호가 잘못되었습니다."],
  "密码不正确": ["Incorrect password.","パスワードが違います。","암호가 잘못되었습니다."],
  "请填写有效的目录名": ["Enter a valid folder name.","有効なフォルダー名を入力してください。","올바른 폴더 이름을 입력하세요."],
  "已有同名文件或目录": ["A file or folder with that name already exists.","同じ名前のファイルまたはフォルダーがあります。","같은 이름의 파일 또는 폴더가 이미 있습니다."],
  "文件名无效或不允许上传快捷方式": ["Invalid file name or unsupported shortcut.","無効なファイル名または許可されないショートカットです。","파일 이름이 잘못되었거나 바로 가기 파일입니다."],
  "文件超过单个文件大小上限": ["This file exceeds the size limit.","ファイルが上限サイズを超えています。","파일 크기가 한도를 초과했습니다."],
  "请填写有效的提交人姓名，最多 48 个字符": ["Enter a valid sender name of up to 48 characters.","提出者名を 48 文字以内で入力してください。","제출자 이름을 48자 이내로 입력하세요."],
  "上传超时": ["Upload timed out.","アップロードがタイムアウトしました。","업로드 시간이 초과되었습니다."],
  "上传中断": ["Upload interrupted.","アップロードが中断されました。","업로드가 중단되었습니다."]
};
 const languages = {'zh-CN':'简体中文', en:'English', ja:'日本語', ko:'한국어'};
 const storageKey = 'rustshare.language';
 const select = document.getElementById('language');
 for(const [code,name] of Object.entries(languages)) select.add(new Option(name,code));
 let code = 'zh-CN';
 try {
   const saved = localStorage.getItem(storageKey);
   if(Object.hasOwn(languages,saved)) code = saved;
 } catch {} // Private browsers may disable storage.

 const column = {en:0,ja:1,ko:2};
 function tr(key,...values){
   const template = messages[key]?.[column[code]] ?? key;
   return template.replace(/\{(\d+)\}/g, (match,i)=>values[i] ?? match);
 }
 // Bind the original text/attribute nodes, so replacing their contents with
 // file names or user input never turns those values into translation keys.
 const bindings = new WeakMap();
 function say(element,key,...values){
   element.textContent=tr(key,...values);
   if(element.firstChild) bindings.set(element.firstChild,[key,...values]);
 }
 function localAttr(element,name,key,...values){
   element.setAttribute(name,tr(key,...values));
   bindings.set(element.getAttributeNode(name),[key,...values]);
 }
 function visit(node,initial){
   if(initial && Object.hasOwn(messages,node.nodeValue)) bindings.set(node,[node.nodeValue]);
   const args=bindings.get(node);
   if(args) node.nodeValue=tr(...args);
 }
 function translate(root,initial){
   const text=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);
   while(text.nextNode()) visit(text.currentNode,initial);
   for(const element of root.querySelectorAll('[placeholder],[title],[aria-label]')){
     for(const attr of element.attributes) visit(attr,initial);
   }
   for(const template of root.querySelectorAll('template')) translate(template.content,initial);
 }
 function apply(initial){
   document.documentElement.lang=code;
   select.value=code;
   translate(document,initial);
 }
 select.addEventListener('change',()=>{
   code=select.value;
   try{localStorage.setItem(storageKey,code)}catch{}
   apply(false);
   document.dispatchEvent(new Event('rustshare-language'));
 });
 apply(true);
 return {tr,say,localAttr,language:()=>code};
})();
