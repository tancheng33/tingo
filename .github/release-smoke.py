"""Exercise a packaged Tingo against its built-in fictional meeting only."""
import hashlib, http.server, json, os, pathlib, re, shutil, subprocess, sys, tempfile, threading, time, urllib.error, urllib.parse, urllib.request

P=pathlib.Path
win=sys.platform=="win32"
def check(cond,message):
    if not cond: raise RuntimeError(message)
class Fixture(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        content = self.rfile.read(int(self.headers.get('Content-Length','0')))
        self.server.requests.append(content)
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

def test(binary,wd,version,mode='fresh',models=None,runner=None):
    root=wd/'meetings'
    root.mkdir(exist_ok=(mode=='upgraded'))
    def fingerprint(directory):
        return {f.name:hashlib.sha256(f.read_bytes()).hexdigest() for f in directory.iterdir()
                if f.is_file() and f.suffix in ['.m4a','.md','.json']}
    if mode=='upgraded':
        seed=json.loads((wd/'installed-baseline.json').read_text('utf8'))
        check(fingerprint(root/seed['folder'])==seed['files'],'Installer modified old files')
    server=http.server.HTTPServer(('127.0.0.1',0),Fixture)
    server.requests=[]
    threading.Thread(target=server.serve_forever,daemon=True).start()
    config=wd/'config.toml'
    config.write_text('[llm]\nbase_url = "http://127.0.0.1:%d/v1"\nmodel = "fixture"\napi_key = "test-only"\n[obsidian]\nauto = false\nvault = ""\n'%server.server_port,encoding='utf8')
    if models:
        with config.open('a',encoding='utf8') as file:
            file.write('\n[storage]\nmodels = '+json.dumps(str(models),ensure_ascii=False)+'\n')
    env={k:v for k,v in os.environ.items() if not k.startswith(('TINGO_','JIYAO_','GH_','GITHUB_','APPLE_','TAURI_SIGNING_'))}
    env.update(TINGO_ROOT=str(root),TINGO_CONFIG=str(config))
    if not win:
        home=wd/'home'
        home.mkdir(exist_ok=True)
        env.update(HOME=str(home),CFFIXED_USER_HOME=str(home),TMPDIR=str(wd),NO_PROXY='127.0.0.1,localhost')
    proc=subprocess.Popen([str(binary)]+(runner or []),env=env,cwd=wd)
    try:
        base='http://127.0.0.1:%d/api/'%app_port(proc)
        opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
        def call(route,body=None,method=None):
            headers={'X-Tingo-Lang':'en'}
            if body is not None:
                headers['Content-Type']='application/json'
            req=urllib.request.Request(base+route,method=method,headers=headers,data=None if body is None else json.dumps(body).encode())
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
        if models:
            check(P(info['models_dir']).resolve()==models.resolve(),'Model path is not isolated')
        if mode=='seed':
            folder=call('demo',{})['id']
            snap=call('meetings/'+urllib.parse.quote(folder,safe=''))
            digests=fingerprint(root/folder)
            check(snap['audio'] and 'transcript.json' in digests and len(snap['turns'])>3,'Missing seed')
            (wd/'installed-baseline.json').write_text(json.dumps(dict(folder=folder,files=digests,turns=snap['turns'])),encoding='utf8')
            print('PASS previous build saved sample, transcript and audio',flush=True)
            return
        if mode=='upgraded':
            folder=seed['folder']
            previous=call('meetings/'+urllib.parse.quote(folder,safe=''))
            check(previous['audio'] and previous['turns']==seed['turns'],'Meeting changed on upgrade')
            check(fingerprint(root/folder)==seed['files'],'Startup changed existing meeting files')
            print('PASS previous build meeting unchanged after upgrade and restart',flush=True)
        else:
            folder=call('demo',{})['id']
        check(info['quick_notes'],'Missing quick notes')
        catalog=call('models')
        entries={r['id']:r for r in catalog['models']}
        check(catalog['active']=='x-asr' and entries['x-asr']['default'] and not entries['x-asr-int8']['default'],'Wrong default ASR')
        print('PASS standard X-ASR default and INT8 optional',flush=True)
        path='meetings/'+urllib.parse.quote(folder,safe='')
        before=call(path)
        check(before['audio'] and len(before['speaker_list'])==4,'Sample missing')
        change=call(path+'/corrections',dict(action='replace',revision=before['transcript_revision'],occurrences=[0,2],**{'from':'注册','to':'注册流程'}))
        check(change['last_correction']['count']==2 and change['turns']!=before['turns'],'Replace failed')
        undo=call(path+'/corrections',dict(action='undo',revision=change['transcript_revision']))
        check(undo['turns']==before['turns'] and undo['minutes']==before['minutes'],'Undo failed')
        print('PASS sample, selective correction and undo',flush=True)
        if win and os.environ.get('GITHUB_ACTIONS')=='true' and os.environ.get('RUNNER_ENVIRONMENT')=='github-hosted':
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
        ns=path+'/notes'
        blank=call(ns)
        check(not blank['notes'],'Unexpected existing notes')
        marker='TINGO_FIXTURE_PRIVATE_372'
        notes=[dict(ms=3000,text='Follow up',kind='todo'),dict(ms=1000,text=marker,kind='decision'),
               dict(ms=2000,text='Why?',kind='question')]
        first=call(ns,dict(revision=blank['revision'],notes=notes),'PUT')
        check(first['notes']==sorted(notes,key=lambda v:v['ms']) and call(ns)==first,'Note round trip')
        try:
            call(ns,dict(revision=blank['revision'],notes=[]),'PUT')
        except RuntimeError as e:
            check(e.args[0][:2]==(ns,409),'Expected a conflict for stale edits')
        else:
            raise RuntimeError('Overwrote notes from a stale revision')
        check(call(ns)==first and call(path)['turns']==before['turns'],'Stale save modified notes or transcript')
        print('PASS timestamped notes, categories, ordering and stale edits',flush=True)
        def summarize(body):
            server.requests.clear()
            wait(call(path+'/summarize',body,'POST'),60)
            check(server.requests,'No local summary request')
            return any(marker.encode() in request for request in server.requests)
        consent=dict(notes_revision=first['revision'],model='fixture',base_url=f'http://127.0.0.1:{server.server_port}/v1',obsidian_auto=False)
        check(call('config')['obsidian']['auto'] is False,'Expected isolated Obsidian config')
        try:
            summarize({**consent,'obsidian_auto':True})
        except RuntimeError as e:
            check(e.args[0][:2]==(path+'/summarize',409) and not server.requests,'Stale settings did not block the summary')
        else:
            raise RuntimeError('Accepted mismatched summary destination')
        print('PASS confirmation bound to settings, no request on mismatch',flush=True)
        check(not summarize(None),'Summary included notes by default')
        check(summarize(consent),'Explicitly included note missing')
        check(not summarize(None),'One-time consent leaked into next summary')
        check(call(ns)==first,'Generating minutes changed notes')
        print('PASS notes excluded by default, one-time opt-in and reset',flush=True)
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
        compact='x-asr-int8'
        if not next(x['ready'] for x in call('models')['models'] if x['id']==compact):
            check(win,'Expected local compact model')
            wait(call('models/'+compact+'/download',{'source':'github'}),550)
        check(call('models/'+compact+'/use',{})['active']==compact,'Cannot select compact')
        check(call('models')['active']==compact,'Compact model not active')
        wait(call('meetings/'+other+'/process',{}),180)
        refreshed=call('meetings/'+other)
        check(len(refreshed['turns'])>3 and refreshed['audio'],'No compact transcript')
        check(call('models/x-asr/use',{})['active']=='x-asr','Cannot restore standard model')
        check(call(ns)==first,'Notes changed while processing another meeting')
        print('PASS compact INT8 sample transcription and return to standard',len(refreshed['turns']),flush=True)
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:proc.wait(timeout=12)
            except subprocess.TimeoutExpired:proc.kill();proc.wait()
        server.shutdown()
if __name__=='__main__':
    app=P(sys.argv[1]).resolve()
    if len(sys.argv)==3:
        with tempfile.TemporaryDirectory(prefix='tingo-smoke-') as temp:
            test(app,P(temp),sys.argv[2])
    else:
        mode=sys.argv[3]
        check(mode in ('seed','upgraded'),'Invalid test mode')
        base=P(sys.argv[4]).resolve()
        if mode=='seed':
            base.mkdir()
        test(app,base,sys.argv[2],mode)
