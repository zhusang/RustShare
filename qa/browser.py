from pathlib import Path
from urllib.parse import urljoin, unquote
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
read,inbox,exchange,private=json.loads(manifest.read_text())
errors=[]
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
    page.locator('#search').fill('课程')
    expect(page.locator('.directory')).to_have_count(1)
    page.locator('.directory').click()
    assert unquote(page.url)==read
    expect(page.locator('.row')).to_have_count(7)
    page.locator('.home').click()
    expect(page.locator('.directory')).to_have_count(5)
    page.goto(read+'/')
    expect(page.locator('.row')).to_have_count(7)
    assert page.evaluate('document.body.scrollWidth')<=390
    assert not page.locator('#toggle').is_visible()
    page.screenshot(path=root/'mobile.png',full_page=True)
    page.locator('#search').fill('风景')
    expect(page.locator('.row')).to_have_count(1)
    page.locator('.item').click()
    expect(page.locator('img')).to_be_visible()
    page.wait_for_function('document.querySelector("img").naturalWidth > 0')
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
    with page.expect_download() as event:
        page.locator('.item',has_text='课程说明').click()
    dl=event.value
    assert dl.suggested_filename=='课程说明.txt' and dl.path().read_bytes()==b'Study'
    print('OK mobile list / search / preview / download')
    page.goto(inbox)
    expect(page.locator('#picker')).to_be_visible()
    page.screenshot(path=root/'inbox.png',full_page=True)
    page.locator('#files').set_input_files([dict(name='张三.xlsx',mimeType='application/octet-stream',buffer=b'work'),dict(name='张三.xlsx',mimeType='application/octet-stream',buffer=b'work2')])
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
    page.locator('#login button[type=submit]').click()
    expect(page.locator('#toggle')).to_be_visible()
    page.locator('#toggle').click()
    page.locator('#files').set_input_files(dict(name='😀 作业.txt',mimeType='text/plain',buffer=b'sample data'))
    page.locator('#send').click()
    expect(page.locator('.item',has_text='😀 作业.txt')).to_be_visible()
    page.reload()
    expect(page.locator('.item',has_text='😀 作业.txt')).to_be_visible()
    print('OK password rejection / sessions / exchange')
    desktop=b.new_page(viewport={"width":1100,"height":760})
    desktop.goto(home)
    expect(desktop.locator('.directory')).to_have_count(5)
    desktop.screenshot(path=root/'home.png',full_page=True)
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
    desktop.locator('#newFolder').click()
    desktop.locator('#createName').fill('目录测试')
    desktop.locator('#createSubmit').click()
    desktop.locator('.item',has_text='目录测试').click()
    expect(desktop.locator('#crumbs')).to_contain_text('目录测试')
    desktop.locator('#newText').click()
    desktop.locator('#createName').fill('工作记录')
    desktop.locator('#createText').fill('一二三')
    desktop.locator('#createSubmit').click()
    with desktop.expect_download() as ev:
        desktop.locator('.item',has_text='工作记录.txt').click()
    assert ev.value.path().read_text(encoding='utf-8')=='一二三'
    (root/'上传样例'/'二级目录').mkdir(exist_ok=True,parents=True)
    (root/'上传样例'/'二级目录'/'内容.txt').write_text('one',encoding='utf8')
    desktop.locator('#directory').set_input_files(root/'上传样例')
    desktop.locator('#send').click()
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
    page.reload()
    expect(page.locator('#who')).to_have_text('只读成员')
    page.locator('#logout').click()
    expect(page.locator('#username')).to_be_visible()
    login(page,'小林','writer-test')
    expect(page.locator('#newText')).to_be_visible()
    assert page.evaluate('document.body.scrollWidth')<=390
    page.screenshot(path=root/'mobile-writer.png',full_page=True)
    print('OK guest / users / logout / permissions / subdirectories / create text and folders')
    print('JS errors',errors)
    assert not errors
    b.close()

