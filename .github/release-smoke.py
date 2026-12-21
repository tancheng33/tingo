"""Exercise a packaged Tingo against its built-in fictional meeting only."""
import http.server, json, os, pathlib, re, shutil, subprocess, sys, tempfile, threading, time, urllib.error, urllib.parse, urllib.request

P=pathlib.Path
win=sys.platform=="win32"
def check(cond,message):
    if not cond: raise RuntimeError(message)
class Fixture(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length","0")))
        if self.path.endswith('chat/completions'):
            self.send_response(200)
            self.send_header("Content-Type","text/event-stream")
            self.end_headers()
            result={"choices":[{"delta":{"content":"# Sample\n\n## Summary\nFixture meeting.\n\n## Action Items\n- Check the transcript."}}]}
            self.wfile.write(('data: '+json.dumps(result)+'\n\ndata: [DONE]\n\n').encode())
        else:
            self.send_response(404);self.end_headers()
    def log_message(self,*args):pass

def app_port(proc):
    for _ in range(50):
        check(proc.poll() is None,'App exited before reaching startup')
        if win:
            raw=subprocess.check_output(['netstat','-ano','-p','tcp'],text=True,errors='replace')
            ports=[r.split()[1].split(':')[-1] for r in raw.splitlines() if 'LISTENING' in r and r.split()[-1]==str(proc.pid) and r.split()[1].startswith('127.0.0.1:')]
        else:
            raw=subprocess.run(['lsof','-nP','-a','-p',str(proc.pid),'-iTCP','-sTCP:LISTEN'],capture_output=True,text=True).stdout
            ports=re.findall(r'127\.0\.0\.1:(\d+) ',raw)
        if ports:return int(ports[0])
        time.sleep(1)
    raise RuntimeError('No local service for installed app')

def test(binary,wd,version):
    root=wd/'meetings';root.mkdir()
    server=http.server.HTTPServer(('127.0.0.1',0),Fixture)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    config=wd/'config.toml'
    config.write_text('[llm]\nbase_url = "http://127.0.0.1:%d/v1"\nmodel = "fixture"\napi_key = "test-only"\n'%server.server_port,encoding='utf8')
    env={k:v for k,v in os.environ.items() if not k.startswith(('TINGO_','JIYAO_','GH_','GITHUB_','APPLE_','TAURI_SIGNING_'))}
    env.update(TINGO_ROOT=str(root),TINGO_CONFIG=str(config))
    proc=subprocess.Popen([str(binary)],env=env,cwd=wd)
    try:
        base='http://127.0.0.1:%d/api/'%app_port(proc)
        opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
        def call(route,body=None,method=None):
            req=urllib.request.Request(base+route,method=method,headers={'X-Tingo-Lang':'en','Content-Type':'application/json'},data=None if body is None else json.dumps(body).encode())
            try:
                with opener.open(req,timeout=120) as resp:return json.load(resp)
            except urllib.error.HTTPError as e:
                raise RuntimeError((route,e.code,e.read()[:300])) from None
        info=call('env')
        check(P(info['root']).resolve()==root.resolve(),'Meetings folder not isolated')
        check(info['version']==version and info['voice_memory'],'Unexpected version or missing voice memory')
        check(call('config')['base_url']==f'http://127.0.0.1:{server.server_port}/v1','Config not isolated')
        print('PASS packaged startup',info['platform'],version,flush=True)
        check(call('voices')=={'enabled':False,'profiles':[]},'Voice memory not off by default')
        folder=call('demo',{})['id']
        path='meetings/'+urllib.parse.quote(folder,safe='')
        before=call(path)
        check(before['audio'] and len(before['speaker_list'])==4,'Sample missing')
        change=call(path+'/corrections',dict(action='replace',revision=before['transcript_revision'],occurrences=[0,2],**{'from':'注册','to':'注册流程'}))
        check(change['last_correction']['count']==2 and change['turns']!=before['turns'],'Replace failed')
        undo=call(path+'/corrections',dict(action='undo',revision=change['transcript_revision']))
        check(undo['turns']==before['turns'] and undo['minutes']==before['minutes'],'Undo failed')
        print('PASS sample, selective correction and undo',flush=True)
        if win:
            capture=call('record/test',{'seconds':2})
            print('Capture probe on disposable Windows host',capture,flush=True)
        def wait(job,limit):
            for i in range(limit):
                result=next(j for j in call('jobs')['jobs'] if j['id']==job['id'])
                if result['state']=='done':return
                if result['state']=='error':raise RuntimeError(result['error'][:300])
                if i%30==0:print(result['state'],result.get('stage'),flush=True)
                time.sleep(1)
            raise RuntimeError('Timed out waiting for '+job['kind'])
        if not info['model_cached']:
            check(win,'Use preinstalled Mac models only')
            wait(call('models/download',{'source':'github'}),550)
        check(call('env')['model_cached'],'Missing local model')
        voices=call(path+'/voices',dict(revision=undo['transcript_revision'],speakers=[0,1,2,3],consent=True))
        check(voices['enabled'] and len({v['id'] for v in voices['profiles']})==4,'Failed to save independent profiles')
        print('PASS four fictional voices enrolled',flush=True)
        audio=next((root/folder).glob('*.m4a'))
        other='2026-10-30_0900_Smoke'
        (root/other).mkdir()
        shutil.copy2(audio,root/other/audio.name)
        wait(call('meetings/'+other+'/process',{}),180)
        new=call('meetings/'+other)
        people=new['speaker_list']
        identified=[p['suggestion'] for p in people if p['suggestion']]
        check(len(new['turns'])>3 and len(identified)>0,'Missing transcript or suggestions')
        check(all(not p['recognized'] and not p['custom'] for p in people),'Unexpected automatic name')
        check(set(identified)<={s['name'] for s in before['speaker_list']},'Unknown suggested name')
        check(not json.loads((root/other/'transcript.json').read_bytes()).get('speaker_names'),'Unexpected persisted speaker name')
        check(not call('voices',{'enabled':False},'PUT')['enabled'],'Cannot pause')
        check(not any(s['suggestion'] for s in call('meetings/'+other)['speaker_list']),'Pause did not hide suggestions')
        check(call('voices',{'enabled':True},'PUT')['enabled'],'Cannot resume')
        people=call('meetings/'+other)['speaker_list']
        pick=next(i for i,p in enumerate(people) if p['suggestion'])
        names=['']*len(people)
        names[pick]=people[pick]['suggestion']
        updated=call('meetings/'+other+'/speakers',dict(names=names,revision=new['transcript_revision']),'PUT')
        saved=updated['speaker_list'][pick]
        check(saved['custom'] and saved['name']==names[pick] and not saved['suggestion'],'Confirmation did not persist')
        check(sum(bool(s['custom']) for s in updated['speaker_list'])==1,'Unselected suggestions were applied')
        check(updated['minutes']==new['minutes'],'Previous minutes changed on rename')
        print('PASS suggestions only, pause, resume and one explicit confirmation',flush=True)
        for v in voices['profiles']:call('voices/'+v['id'],method='DELETE')
        check(call('voices')=={'enabled':False,'profiles':[]},'Cannot clear local profiles')
        final=call('meetings/'+other)['speaker_list']
        check(final[pick]['name']==names[pick] and not any(s['suggestion'] for s in final),'Forget changed confirmed name or left suggestions')
        print('PASS packaged sample decoding, offline ASR, cross-meeting voice matches, pause and forget. Paragraphs',len(new['turns']),'matched speakers',len(identified),flush=True)
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:proc.wait(timeout=12)
            except subprocess.TimeoutExpired:proc.kill();proc.wait()
        server.shutdown()
if __name__=='__main__':
    with tempfile.TemporaryDirectory(prefix='tingo-smoke-') as temp:
        test(P(sys.argv[1]).resolve(),P(temp),sys.argv[2])
