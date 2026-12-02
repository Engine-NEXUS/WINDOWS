import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import vm from 'node:vm';
const read = p => readFileSync(process.env.NEXUS_AGENT_CONTRACT_ROOT ? join(process.env.NEXUS_AGENT_CONTRACT_ROOT,p) : new URL('../'+p,import.meta.url),'utf8');
test('a finish is announced only once the shared lifecycle no longer sees the agent busy',()=>{
 const s=read('src-tauri/src/agent_attention.rs');
 // receipts keep running underneath the Agent Island (poll with away=true never claims or announces)
 assert.ok(s.includes('agent_lifecycle_runtime::poll(&app, true)'));
 // a raw Stop hook is not an end: the loop defers while the lifecycle still sees work in progress
 const gate=s.indexOf('agent_lifecycle_runtime::busy_since(a.name(), started)');
 assert.ok(gate>0);
 // (an earlier insert exists only for a finish already told by finish_now; the one that lets a finish be announced is the last)
 assert.ok(gate<s.lastIndexOf('stops.insert(a.name(), stop)'));
 // and nothing is announced before that gate
 assert.ok(gate<s.indexOf('finished_line(a.label())'));
});
test('Windows power assertions are serialized on a dedicated owner thread',()=>{
 assert.ok(read('src-tauri/src/keep_awake.rs').includes('PowerThread'));
});
test('file quiescence cannot announce that an agent finished',()=>{
 const s=read('src-tauri/src/agent_watch.rs');
 assert.ok(!s.includes('last_activity.elapsed() >= Duration::from_secs(6)'));
 assert.ok(!s.includes('response is ready, sir. It has finished running.'));
});
test('hook identity is carried all the way into the shared lifecycle',()=>{
 assert.ok(read('src-tauri/src/webhook.rs').includes('agent_lifecycle_runtime::record_hook'));
 assert.ok(read('src-tauri/src/agent_hooks.rs').includes('pub identity: crate::agent_lifecycle::Identity'));
});
for (const name of ['OPENCODE','KILO']) test(`${name} actual plugin preserves identity on start, wait and stop and excludes children`,async()=>{
 const text=read('src-tauri/src/agent_hooks.rs');
 const marker=`const ${name}_PLUGIN_TEMPLATE: &str = r###"`;
 const raw=text.split(marker)[1]?.split('"###;')[0];assert.ok(raw);
 const posts=[];
 const source=raw.replace(/export default[^;]+;/g,'');
 const context=vm.createContext({process:{env:{NEXUS_WATCH_ID:'owned-1'}},AbortSignal,
  fetch:async(url,request)=>{posts.push({url,body:JSON.parse(request.body)});}});
 const factory=vm.runInContext(source+`; server`,context);
 const client={session:{get:async({path})=>{if(path.id==='unknown')throw Error('offline');return{data:{parentID:path.id==='child'?'root':undefined}};},messages:async()=>({data:[]})}};
 const hooks=await factory({client});
 for(const sessionID of ['root','child','unknown']) {
  await hooks.event({event:{type:'message.updated',properties:{info:{sessionID,role:'user',id:'m1'}}}});
  await hooks.event({event:{type:'permission.asked',properties:{sessionID}}});
  await hooks.event({event:{type:'session.idle',properties:{sessionID}}});
 }
 assert.equal(posts.length,3);
 assert.deepEqual(posts.map(p=>p.body.session_id),['root','root','root']);
 assert.ok(posts.every(p=>p.body.nexus_watch_id==='owned-1'));
 assert.equal(posts[0].body.event_id,'user:m1');
});
test('OpenCode 2 loads the plugin and reports the turn, each tool, the wait and the reply',async()=>{
 const raw=read('src-tauri/src/agent_hooks.rs').split('const OPENCODE_PLUGIN_TEMPLATE: &str = r###"')[1].split('"###;')[0];
 // the shape OpenCode 2 demands: a default export with an id and a setup function
 const source=raw.replace('export default','globalThis.plugin =');
 const posts=[];
 const context=vm.createContext({process:{env:{}},AbortSignal,AbortController,
  fetch:async(url,request)=>{posts.push({event:url.split('event=')[1],body:JSON.parse(request.body)});}});
 vm.runInContext(source,context);
 assert.equal(context.plugin.id,'nexus-agent-event');
 assert.equal(typeof context.plugin.setup,'function');
 const call=(sessionID,type,data={})=>({type,data:{sessionID,...data}});
 const events=['root','child','unknown'].flatMap(s=>[
  call(s,'session.execution.started'),
  call(s,'session.tool.input.started',{id:'t1',name:'bash'}),
  call(s,'session.tool.called',{id:'t1',input:{command:'cargo test',content:'SECRET FILE TEXT'}}),
  call(s,'session.tool.success',{id:'t1'}),
  call(s,'permission.asked'),
  call(s,'session.text.ended',{text:'All tests passed.'}),
  call(s,'session.execution.succeeded'),
 ]);
 let asked;
 let finished;
 const done=new Promise(r=>{finished=r;});
 const dispose=context.plugin.setup({location:{directory:'D:/work'},
  session:{get:async({sessionID})=>{if(sessionID==='unknown')throw Error('offline');return{data:{parentID:sessionID==='child'?'root':undefined}};}},
  event:{subscribe:(input)=>{asked=input;return(async function*(){yield* events;finished();})();}}});
 assert.equal(typeof dispose,'function');
 await done;
 assert.ok(events.every(e=>asked.types.includes(e.type)),'every handled event is subscribed');
 assert.deepEqual(posts.map(p=>p.event.split('&')[0]),['start','pretool','posttool','notification','stop']);
 assert.ok(posts.every(p=>p.body.session_id==='root'&&p.body.cwd==='D:/work'));
 assert.deepEqual(posts[1].body.tool_input,{command:'cargo test'},'file contents are never sent');
 assert.equal(posts[1].body.tool_name,'bash');
 assert.equal(posts[4].body.status,'succeeded');
 assert.equal(posts[4].body.last_assistant_message,'All tests passed.');
 dispose();
 assert.ok(asked.signal.aborted);
});
