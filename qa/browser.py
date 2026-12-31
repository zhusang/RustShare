from pathlib import Path
from urllib.parse import urljoin, unquote, urlsplit, parse_qs
from zipfile import ZipFile
from playwright.sync_api import sync_playwright,expect
import json, time, os, sys, subprocess
root=Path(__file__).resolve().parents[1]/'.work'
root.mkdir(exist_ok=True)
manifest=root/'fixture.json'
if '--client' not in sys.argv:
    if manifest.exists():
        raise SystemExit('Another fixture is active in .work')
    for options,out in [
        (['-i','testsrc=size=320x240:duration=1:rate=24','-pix_fmt','yuv420p'],'分享会.mp4'),
        (['-i','sine=frequency=500:duration=1'],'语音.mp3'),
        (['-i','color=c=0x068571:s=320x200','-frames:v','1'],'风景.png')]:
        subprocess.run(['ffmpeg','-loglevel','error','-f','lavfi',*options,'-y',str(root/out)],check=True)
    (root/'日程表.xlsx').write_bytes(b'file listing fixture')
    with sync_playwright() as p:
        b=p.chromium.launch()
        doc=b.new_page()
        doc.set_content('<h1>RustShare - Test</h1><h2 style="break-before:page">Page 2</h2>')
        doc.pdf(path=root/'培训手册.pdf')
        b.close()
    server=subprocess.Popen(['cargo','test','--release','--locked','browser_fixture','--','--ignored'],cwd=root.parent)
    try:
        for _ in range(600):
            if manifest.exists() or server.poll() is not None:break
            time.sleep(1)
        if not manifest.exists():raise RuntimeError('Fixture did not start')
        subprocess.run([sys.executable,str(Path(__file__).resolve()),'--client'],check=True)
    finally:
        manifest.unlink(missing_ok=True)
        assert server.wait(timeout=20)==0
    raise SystemExit(0)
for _ in range(120):
    if manifest.exists():break
    time.sleep(1)
read,inbox,exchange,private,single=json.loads(manifest.read_text())
errors=[]

def download_folder(tab,button,name):
    with tab.expect_download() as event:
        button.click()
    download=event.value
    assert download.suggested_filename==name+'.zip'
    with ZipFile(download.path()) as archive:
        assert archive.testzip() is None
        assert archive.getinfo(name+'/').is_dir()
        assert all(path.startswith(name+'/') for path in archive.namelist())
        return {path:archive.read(path) for path in archive.namelist()}

def copy_link(tab,container,path):
    tab.context.grant_permissions(['clipboard-read','clipboard-write'])
    tab.bring_to_front()
    container.locator('.copy-link').click()
    expect(tab.locator('#alert')).to_be_visible()
    expect(tab.locator('#alert')).to_have_text('下载链接已复制')
    url=tab.evaluate('navigator.clipboard.readText()')
    assert url==container.locator('a[download]').evaluate('a=>a.href')
    assert parse_qs(urlsplit(url).query)=={'path':[path],'view':['false']}
    return url

with sync_playwright() as p:
    b=p.chromium.launch()
    page=b.new_page(viewport={"width":390,"height":844}, is_mobile=True,has_touch=True,device_scale_factor=1)
    page.set_default_timeout(5000)
    page.on('pageerror',lambda e:errors.append(str(e)))
    page.on('console',lambda m:print('Browser:',m.text[:200]) if m.type=='error' else None)
    home=urljoin(read,'/')
    assert read.endswith('/课程资料') and exchange.endswith('/设计素材%20%231') and '/s/' in inbox
    page.goto(home)
    expect(page.locator('.directory')).to_have_count(5)
    assert page.evaluate('document.body.scrollWidth')<=390
    expect(page.locator('body')).not_to_contain_text('周报收集')
    page.screenshot(path=root/'home-mobile.png',full_page=True)
    def language(tab,code):
        tab.locator('#language').select_option(code)
        expect(tab.locator('html')).to_have_attribute('lang',code)
        assert tab.evaluate('document.documentElement.scrollWidth<=innerWidth')
    for code,title in [('ja','共有フォルダー'),('ko','공유 폴더'),('en','Shared folders')]:
        language(page,code)
        expect(page.locator('h1')).to_contain_text(title)
        expect(page.locator('.directory',has_text='课程资料')).to_be_visible()
    page.reload()
    expect(page.locator('#language')).to_have_value('en')
    expect(page.locator('#search')).to_have_attribute('placeholder','Search folders')
    page.screenshot(path=root/'home-mobile-en.png',full_page=True)
    page.locator('#search').fill('课程')
    expect(page.locator('.directory')).to_have_count(1)
    page.locator('.directory').click()
    assert unquote(page.url)==read
    expect(page.locator('.row')).to_have_count(7)
    expect(page.locator('#crumbs')).to_have_text('All files')
    expect(page.locator('#archive')).to_have_text('Download folder as ZIP')
    page.locator('#search').fill('风景')
    language(page,'ko')
    expect(page.locator('#search')).to_have_value('风景')
    expect(page.locator('.row .copy-link')).to_have_attribute('title','다운로드 링크 복사')
    page.locator('.item').click()
    expect(page.locator('#save')).to_have_text('다운로드')
    expect(page.locator('#preview .copy-link')).to_have_attribute('title','다운로드 링크 복사')
    page.locator('#close').click()
    language(page,'zh-CN')
    page.locator('.home').click()
    expect(page.locator('.directory')).to_have_count(5)
    page.goto(read+'/')
    expect(page.locator('.row')).to_have_count(7)
    assert page.evaluate('document.body.scrollWidth')<=390
    assert not page.locator('#toggle').is_visible()
    expect(page.locator('.row .copy-link')).to_have_count(6)
    expect(page.locator('.row',has_text='活动照片').locator('.copy-link')).to_have_count(0)
    page.screenshot(path=root/'mobile.png',full_page=True)
    photos=page.get_by_role('button',name='打包下载 活动照片')
    assert download_folder(page,photos,'活动照片')=={'活动照片/':b''}
    expect(page.locator('.row')).to_have_count(7)
    page.locator('#search').fill('风景')
    expect(page.locator('.row')).to_have_count(1)
    data=download_folder(page,page.locator('#archive'),'课程资料')
    assert data['课程资料/课程说明.txt']==b'Study' and '课程资料/活动照片/' in data
    expect(page.locator('#search')).to_have_value('风景')
    page.locator('.item').click()
    expect(page.locator('img')).to_be_visible()
    page.wait_for_function('document.querySelector("img").naturalWidth > 0')
    preview=page.locator('#preview')
    image_link=copy_link(page,preview,'风景.png')
    image=page.request.get(image_link)
    assert image.headers['content-disposition'].startswith('attachment;') and image.body()==(root/'风景.png').read_bytes()
    # Simulate clipboard restrictions on HTTP, including copying from a modal.
    page.evaluate('''() => {
        Object.defineProperty(navigator, 'clipboard', {value:undefined, configurable:true});
        document.execCommand=()=>false;
    }''')
    preview.locator('.copy-link').click()
    expect(page.locator('#linkText')).to_have_value(image_link)
    expect(page.locator('#alert')).to_be_hidden()
    assert page.locator('#linkText').evaluate('e=>e.selectionStart===0 && e.selectionEnd===e.value.length')
    page.locator('#copyDialog button').click()
    expect(preview).to_be_visible()
    page.evaluate('delete document.execCommand')
    page.locator('#close').click()
    page.locator('#search').fill('')
    page.locator('.item',has_text='培训手册').click()
    expect(page.locator('.sheet canvas')).to_be_visible()
    page.locator('.navigation button',has_text='下一页').click()
    expect(page.locator('.navigation span')).to_have_text('2 / 2')
    page.locator('.navigation button',has_text='＋').click()
    page.wait_for_timeout(220)
    assert page.evaluate('document.body.scrollWidth')<=390
    page.locator('#close').click()
    page.locator('.item',has_text='活动照片').click()
    expect(page.locator('.empty',has_text='这个目录')).to_be_visible()
    assert unquote(page.url)==read
    page.locator('.crumbs button').first.click()
    row=page.locator('.row',has_text='课程说明')
    row.locator('.copy-link').click()
    expect(page.locator('#copyDialog')).not_to_be_visible()
    page.evaluate('delete navigator.clipboard')
    assert page.evaluate('navigator.clipboard.readText()')==row.locator('a').evaluate('a=>a.href')
    with page.expect_download() as event:
        page.locator('.item',has_text='课程说明').click()
    dl=event.value
    assert dl.suggested_filename=='课程说明.txt' and dl.path().read_bytes()==b'Study'
    page.goto(single)
    expect(page.locator('#archive')).to_be_hidden()
    single_link=copy_link(page,page.locator('.row'),'课程说明.txt')
    assert '/s/' in single and single_link.startswith(single+'/file?')
    assert page.request.get(single_link).body()==b'Study'
    print('OK mobile list / search / preview / download')
    page.goto(inbox)
    expect(page.locator('#picker')).to_be_visible()
    expect(page.locator('#archive')).to_be_hidden()
    expect(page.locator('.copy-link:visible')).to_have_count(0)
    page.screenshot(path=root/'inbox.png',full_page=True)
    page.locator('#files').set_input_files([dict(name='张三.xlsx',mimeType='application/octet-stream',buffer=b'work'),dict(name='张三.xlsx',mimeType='application/octet-stream',buffer=b'work2')])
    language(page,'ja')
    expect(page.locator('#send')).to_have_text('2 件を送信')
    expect(page.locator('.job')).to_have_count(2)
    language(page,'zh-CN')
    page.locator('#send').click()
    expect(page.locator('#uploadError')).to_have_text('请先填写提交人')
    page.locator('#owner').fill('周四 张三')
    page.locator('#send').click()
    expect(page.locator('.result')).to_have_text(['已保存','已保存'])
    assert page.locator('#jobs').inner_text().find('张三 (1).xlsx')>=0
    page.screenshot(path=root/'uploaded.png',full_page=True)
    print('OK inbox / Chinese name / multiple / no overwrite')
    page.goto(home)
    page.locator('.directory',has_text='设计素材').click()
    assert unquote(page.url)==unquote(exchange)
    expect(page.locator('#login')).to_be_visible()
    page.locator('#password').fill('0000')
    page.locator('#login button[type=submit]').click()
    expect(page.locator('#wrong')).to_have_text('密码不正确')
    page.locator('#password').fill('123456')
    language(page,'en')
    expect(page.locator('#wrong')).to_have_text('Incorrect password.')
    expect(page.locator('#password')).to_have_value('123456')
    page.locator('#login button[type=submit]').click()
    expect(page.locator('#toggle')).to_be_visible()
    expect(page.locator('#toggle')).to_have_text('Upload files')
    page.screenshot(path=root/'mobile-en.png',full_page=True)
    language(page,'zh-CN')
    page.locator('#toggle').click()
    page.locator('#files').set_input_files(dict(name='😀 作业.txt',mimeType='text/plain',buffer=b'sample data'))
    page.locator('#send').click()
    expect(page.locator('.item',has_text='😀 作业.txt')).to_be_visible()
    page.reload()
    expect(page.locator('.item',has_text='😀 作业.txt')).to_be_visible()
    protected_link=copy_link(page,page.locator('.row',has_text='😀 作业.txt'),'😀 作业.txt')
    print('OK password rejection / sessions / exchange')
    desktop=b.new_page(viewport={"width":1100,"height":760})
    desktop.on('pageerror',lambda e:errors.append(str(e)))
    assert desktop.request.get(protected_link).status==401
    response=desktop.goto(protected_link)
    assert response.status==401
    expect(desktop.locator('#authHelp')).to_contain_text('😀 作业.txt')
    desktop.locator('#password').fill('123456')
    with desktop.expect_download() as event:
        desktop.locator('#login button[type=submit]').click()
    assert event.value.suggested_filename=='😀 作业.txt' and event.value.path().read_bytes()==b'sample data'
    assert unquote(desktop.url)==unquote(exchange)
    print('OK direct download from another browser after login / preview / clipboard fallbacks')
    desktop.goto(home)
    expect(desktop.locator('.directory')).to_have_count(5)
    desktop.screenshot(path=root/'home.png',full_page=True)
    language(desktop,'en')
    expect(page.locator('#language')).to_have_value('zh-CN')
    page.locator('#language').select_option('ko')
    expect(desktop.locator('#language')).to_have_value('en')
    language(desktop,'zh-CN')
    language(page,'zh-CN')
    first=desktop.locator('.directory').first.inner_text()
    desktop.locator('#sort').click()
    assert desktop.locator('.directory').last.inner_text()==first
    desktop.locator('#search').fill('没有这个目录')
    expect(desktop.locator('#notice')).to_contain_text('没有匹配')
    desktop.locator('#search').fill('')
    desktop.locator('.directory',has_text='课程资料').click()
    print('OK desktop and mobile home / search / sort / readable links / encoded names')
    desktop.on('console',lambda m:print('Browser:',m.text[:190]) if m.type=='error' else None)
    for selector,stem in [('audio','语音'),('video','分享会'),('canvas','培训手册')]:
        desktop.locator('.item',has_text=stem).click()
        expect(desktop.locator(selector)).to_be_visible()
        if selector!='canvas':
            desktop.wait_for_timeout(350)
            assert desktop.locator(selector).evaluate("e=>e.readyState>0 && !e.error && e.duration>0")
        else:
            desktop.wait_for_timeout(800)
            assert desktop.locator('canvas').evaluate("e=>e.getContext('2d').getImageData(0,0,e.width,e.height).data.some(c=>c<80)")
            desktop.screenshot(path=root/'pdf.png')
        desktop.locator('#close').click()
    def login(tab,name,pw):
        tab.locator('#username').fill(name)
        tab.locator('#password').fill(pw)
        tab.locator('#login button[type=submit]').click()
        expect(tab.locator('#who')).to_have_text(name)
    desktop.locator('#signin').click()
    login(desktop,'小林','writer-test')
    expect(desktop.locator('#newFolder')).to_be_visible()
    desktop.screenshot(path=root/'web-writer.png',full_page=True)
    for code,copy in [('en','Copy download link'),('ja','ダウンロードリンクをコピー'),('ko','다운로드 링크 복사')]:
        language(desktop,code)
        expect(desktop.locator('.row .copy-link').first).to_have_text(copy)
        expect(desktop.locator('.archive-row').first).to_contain_text('ZIP')
        expect(desktop.locator('#who')).to_have_text('小林')
        desktop.screenshot(path=root/f'web-{code}.png',full_page=True)
    language(desktop,'zh-CN')
    desktop.locator('#newFolder').click()
    desktop.locator('#createName').fill('目录测试')
    desktop.locator('#createSubmit').click()
    desktop.locator('.item',has_text='目录测试').click()
    expect(desktop.locator('#crumbs')).to_contain_text('目录测试')
    language(desktop,'ja')
    expect(desktop.locator('#crumbs')).to_contain_text('目录测试')
    expect(desktop.locator('#crumbs')).to_contain_text('上へ')
    language(desktop,'zh-CN')
    desktop.locator('#newText').click()
    desktop.locator('#createName').fill('工作记录 #1+&%')
    desktop.locator('#createText').fill('一二三')
    desktop.locator('#createSubmit').click()
    nested_link=copy_link(desktop,desktop.locator('.row',has_text='工作记录'),'目录测试/工作记录 #1+&%.txt')
    assert page.request.get(nested_link).body()=='一二三'.encode('utf-8')
    with desktop.expect_download() as ev:
        desktop.locator('.item',has_text='工作记录').click()
    assert ev.value.path().read_text(encoding='utf-8')=='一二三'
    (root/'上传样例'/'二级目录').mkdir(exist_ok=True,parents=True)
    (root/'上传样例'/'二级目录'/'内容.txt').write_text('one',encoding='utf8')
    desktop.locator('#directory').set_input_files(root/'上传样例')
    desktop.locator('#send').click()
    expect(desktop.locator('.item',has_text='上传样例')).to_be_visible()
    folder=download_folder(desktop,desktop.locator('#archive'),'目录测试')
    assert folder['目录测试/工作记录 #1+&%.txt']=='一二三'.encode('utf8')
    assert folder['目录测试/上传样例/二级目录/内容.txt']==b'one'
    print('OK ZIP downloads / empty folder / full directory during search / nested files')
    desktop.locator('.item',has_text='上传样例').click()
    desktop.locator('.item',has_text='二级目录').click()
    expect(desktop.locator('.item',has_text='内容.txt')).to_be_visible()
    desktop.locator('#logout').click()
    expect(desktop.locator('#who')).to_have_text('访客')
    expect(desktop.locator('#newFolder')).not_to_be_visible()
    page.goto(private)
    expect(page.locator('#username')).to_be_visible()
    expect(page.locator('#switchAuth')).not_to_be_visible()
    login(page,'只读成员','read-test')
    expect(page.locator('#toggle')).not_to_be_visible()
    folder=download_folder(page,page.get_by_role('button',name='打包下载 目录测试'),'目录测试')
    assert folder['目录测试/上传样例/二级目录/内容.txt']==b'one'
    page.reload()
    expect(page.locator('#who')).to_have_text('只读成员')
    page.locator('#logout').click()
    expect(page.locator('#username')).to_be_visible()
    login(page,'小林','writer-test')
    expect(page.locator('#newText')).to_be_visible()
    assert page.evaluate('document.body.scrollWidth')<=390
    page.screenshot(path=root/'mobile-writer.png',full_page=True)
    page.locator('.item',has_text='目录测试').click()
    member_link=copy_link(page,page.locator('.row',has_text='工作记录'),'目录测试/工作记录 #1+&%.txt')
    desktop.goto(member_link)
    expect(desktop.locator('#username')).to_be_visible()
    with desktop.expect_download() as event:
        login(desktop,'只读成员','read-test')
    assert event.value.path().read_text(encoding='utf-8')=='一二三'
    expect(desktop.locator('#crumbs')).to_contain_text('目录测试')
    expect(desktop.locator('#newText')).not_to_be_visible()
    print('OK guest / users / logout / permissions / subdirectories / create text and folders')
    print('JS errors',errors)
    assert not errors
    b.close()

