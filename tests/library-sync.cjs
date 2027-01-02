'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
let now=10000000;
let onFocus,wake,wakeDelay;
const nodes={},calls=[],notes=[];
const $=key=>nodes[key]??={textContent:'',setAttribute(k,v){this[k]=v;}};
const context={$, $$:key=>[$(key+'-coach'),$(key+'-library')], db:null, started:false,
  Date:class extends Date{static now(){return now;}},
  send:(type,msg,reject)=>calls.push({type,msg,reject}),toast:value=>notes.push(value),
  setTimeout:(fn,delay)=>{wakeDelay=delay;return wake=fn;},clearTimeout:()=>{wake=null;},
  window:{addEventListener:(name,fn)=>{if(name==='focus')onFocus=fn;}}};
const sync=vm.runInNewContext(fs.readFileSync(path.join(__dirname,'../ui/library-sync.js'),'utf8')+'\nLibrarySync',context);
const retry=$('[data-retry]-coach'),list=$('[data-retry]-library'),settings=$('#sync');
sync.init();
assert.ok(retry.hidden&&list.hidden);
sync.progress('正在获取阵容榜 · api.datatft.com');
assert.equal($('#emptyHint').textContent,$('#progress').textContent);
assert.equal($('#libraryPending p').textContent,$('#emptyHint').textContent);
assert.equal($('#syncProgress').textContent,$('#emptyHint').textContent);
assert.ok(!$('#syncProgress').hidden&&$('#dataStatus').hidden&&settings.disabled);
assert.equal(settings['aria-busy'],'true');
assert.equal(sync.artwork({set:19,version:'19.2d',detail:'过期'}),false);
sync.failed({message:'无法连接 DataTFT'});
assert.ok($('#syncProgress').hidden&&!settings.disabled);
assert.equal(settings['aria-busy'],'false');
sync.progress('');
assert.equal($('#emptyHint').textContent,'无法连接 DataTFT');
assert.ok(!retry.hidden&&!list.hidden&&!settings.disabled);
sync.retry();sync.retry();
assert.equal(calls.length,1);
assert.equal(calls[0].type,'sync');
calls[0].reject();
assert.ok(!retry.hidden&&!settings.disabled);
sync.retry();
sync.failed({message:'暂停访问',retryAt:now/1000+120});
sync.progress('');
assert.match($('#syncIssue').textContent,/后可重新同步/);
assert.ok(retry.disabled&&list.disabled&&settings.disabled);
sync.retry();
// A wall-clock correction can put the server deadline after the timer's first
// wake-up. A window that keeps focus must still recover without another click.
now+=117000;
const early=wake;
wake=null;
early();
assert.ok(retry.disabled&&list.disabled&&settings.disabled);
assert.equal(typeof wake,'function');
assert.ok(wakeDelay>=3000&&wakeDelay<4000);
assert.equal(calls.length,2);
now+=4000;
wake();
assert.ok(!retry.disabled&&!list.disabled&&!settings.disabled);
assert.equal(calls.length,2);
assert.equal(notes.length,0);
context.db={set:19};
sync.ready();
context.started=true;
assert.ok(retry.hidden&&list.hidden&&$('#syncIssue').hidden);
assert.equal(wake,null);
$('#emptyTitle').textContent='等待己方棋盘';
sync.progress('同步资料');
sync.failed({message:'样本未更新',retryAt:now/1000+15});
sync.progress('');
assert.match(notes[0],/继续使用本地阵容/);
assert.ok(settings.disabled);
now+=16000;
onFocus();
assert.ok(!settings.disabled);
assert.equal(wake,null);
assert.equal($('#emptyTitle').textContent,'等待己方棋盘');
sync.ready();
assert.equal($('#syncIssue').textContent,'');
assert.equal(calls.length,2);
context.db.version='19.2d';
context.db.catalogAsset='catalog-a';
const diagram=$('#guide button[data-do=strategyDetail]');
const icons={...context.db,detail:'阵容已可用，后台补充图标 24/298'};
assert.ok(sync.artwork(icons));
assert.equal($('#syncProgress').textContent,icons.detail);
assert.equal($('#progress').textContent,icons.detail);
assert.equal(settings['aria-busy'],'false');
assert.ok(!settings.disabled&&!diagram.disabled&&!$('#dataStatus').hidden);
assert.equal($('#diagramStatus').textContent,'');
for(const stale of [{set:18},{version:'19.1'},{catalogAsset:'catalog-b'}]){
  assert.equal(sync.artwork({...icons,...stale,detail:''}),false);
  assert.equal($('#syncProgress').textContent,icons.detail);
}
sync.loadDiagram('101');
sync.artwork({...icons,detail:'阵容已可用，后台补充图标 48/298'});
assert.equal($('#syncProgress').textContent,'加载攻略站位…');
sync.loadDiagram('101');
sync.retry();
assert.ok(diagram.disabled&&settings.disabled);
assert.equal(calls.length,3);
assert.equal(calls[2].type,'strategyDetail');
assert.deepEqual({...calls[2].msg},{id:'101',set:19,version:'19.2d'});
calls[2].reject('未找到攻略');
assert.ok(!settings.disabled&&!diagram.disabled);
assert.match($('#syncProgress').textContent,/48\/298/);
sync.artwork({...icons,detail:''});
assert.equal($('#progress').textContent,'');
assert.ok($('#syncProgress').hidden);
sync.failed({retryAt:now/1000+30,silent:true});
sync.loadDiagram('101');
assert.equal(calls.length,3);
assert.equal(notes.length,2);
assert.match($('#diagramStatus').textContent,/后可重新同步/);
now+=31000;
wake();
assert.ok(!diagram.disabled&&!settings.disabled);
assert.equal($('#diagramStatus').textContent,'');
sync.progress('加载攻略站位…');
sync.failed({retryAt:now/1000+60,scope:'diagram'});
sync.progress('');
assert.match(notes.at(-1),/未能加载站位/);
assert.ok(diagram.disabled&&settings.disabled);
sync.ready();
sync.artwork(icons);
sync.retry();
assert.equal(calls.at(-1).type,'sync');
sync.artwork({...icons,detail:''});
assert.ok(settings.disabled&&diagram.disabled);
assert.match($('#syncProgress').textContent,/准备同步/);
sync.failed({message:'连接超时，请检查网络后重试 · api.datatft.com'});
assert.ok(!settings.disabled&&!diagram.disabled&&$('#syncProgress').hidden);
assert.match($('#syncIssue').textContent,/api\.datatft\.com/);
// The same data refreshes the footer only, even while an editor is active.
let dataRenders=0;
context.Settings={refreshData(){dataRenders++;}};
context.num=n=>String(n);
const active=context.db;
Object.assign(active,{provider:'datatft',asOf:40,battles:500,comps:[{compId:'41'}]});
const checked={provider:'datatft',set:19,version:'19.2d',catalogAsset:'catalog-a',updated:'2027-01-01T12:00:00+08:00',asOf:41};
$('#dataPane').hidden=true;
sync.artwork(icons);
for(const bad of [{provider:'legacy'},{set:17},{version:'19.2a'},{catalogAsset:'b'},{updated:'bad'},{asOf:39},{asOf:null}]){
  assert.equal(sync.checked({...checked,...bad}),false);
  assert.equal(active.asOf,40);
}
assert.ok(sync.checked(checked));
assert.equal(context.db,active);
assert.equal(active.updated,checked.updated);
assert.equal(active.asOf,41);
assert.equal(active.comps[0].compId,'41');
assert.equal(dataRenders,0);
assert.match($('#source').textContent,/500 局.*同步/);
assert.equal($('#syncProgress').textContent,icons.detail);
assert.equal($('#syncIssue').textContent,'');
$('#dataPane').hidden=false;
sync.progress('正在核对并保存阵容…');
assert.ok(sync.checked({...checked,asOf:42}));
assert.equal(dataRenders,1);
const previousNotes=notes.length,previousCalls=calls.length;
sync.failed({retryAt:now/1000+60,silent:true});
assert.equal(settings['aria-busy'],'true');
sync.progress('');
assert.equal(settings['aria-busy'],'false');
assert.ok(settings.disabled&&diagram.disabled);
assert.match($('#syncIssue').textContent,/后可重新同步/);
sync.retry();sync.loadDiagram('41');
assert.equal(notes.length,previousNotes);
assert.equal(calls.length,previousCalls);
now+=61000;
wake();
assert.ok(!settings.disabled&&!diagram.disabled);
assert.equal(calls.length,previousCalls);
context.SeasonBook=require('../ui/season-book');
const missing={kind:'guide',compId:'41',heroes:[{position:'4,3'}]};
active.comps=[missing];
sync.loadDiagram('999',true);
sync.loadDiagram('41',true);
sync.loadDiagram('41',true);
sync.retry();
assert.equal(calls.length,previousCalls+1);
assert.deepEqual({...calls.at(-1).msg},{id:'41',set:19,version:'19.2d',guideOnly:true});
assert.equal($('#syncProgress').textContent,'加载运营攻略…');
calls.at(-1).reject('来源暂未提供');
assert.ok(!settings.disabled&&!diagram.disabled);
assert.match(notes.at(-1),/运营攻略/);
sync.failed({retryAt:now/1000+12,scope:'guide'});
sync.loadDiagram('41',true);
assert.equal(calls.length,previousCalls+1);
assert.match(notes.at(-1),/未能补载攻略/);
now+=13000;
wake();
missing.strategyRosterConflict=true;
sync.loadDiagram('41',true);
assert.equal(calls.length,previousCalls+1);
console.log('PASS • 设置页同步进度、图标独立补齐、攻略站位互斥、首次失败、手动重试、访问限制和缓存保留');

// A partial delivery may arrive during an active sync with a library, a
// pending diagram, or a personal editor sharing the same live object graph.
const guide=id=>({kind:'guide',compId:id,name:'攻略'+id,gameCode:'分享'+id,conditions:[],
  heroes:[{heroId:'1',isCarry:true,position:'4,3'},{heroId:'2',isCarry:false,position:'1,6'}],
  steps:[{peopleNum:6,builds:[{sampleCount:25}]}],strategyKey:'a'.repeat(64),
  strategyGuide:{core:'主力后排',mid:'先留对子'},strategySync:{detail:11,checked:100}});
const one=guide('71'),two=guide('72'),three=guide('73');
delete one.strategyGuide;delete one.strategyKey;
active.comps=[one,two,three];
const heroes=one.heroes,steps=one.steps,teams=active.comps,prior=structuredClone(active);
const delta=c=>({...structuredClone(c),strategyKey:'a'.repeat(64),strategyGuide:{core:'主力后排',mid:'留前排对子',late:'补控制'},
  strategySync:{checked:111,detail:12,source:1000}});
const patch={...checked,updated:'2027-01-01T12:01:03+08:00',asOf:43,baseUpdated:active.updated,changes:[delta(one),delta(two)]};
const clone=structuredClone(patch);
const before=dataRenders;
sync.progress('正在补齐攻略 2 / 32');
sync.artwork(icons);
for(const bad of [{provider:'other'},{set:20},{version:'19.3'},{catalogAsset:'x'},{baseUpdated:null},
  {baseUpdated:patch.updated},{updated:'2026-12-01T12:00:00+08:00'},{asOf:39},{asOf:'43'},{updated:'invalid'},
  {changes:null},{changes:[]},{changes:[delta(one),delta(one)]},{changes:[{...delta(one),compId:'unknown'}]},
  {changes:[{...two,strategySync:{checked:555,detail:12}}]}]){
  assert.equal(sync.guides({...patch,...bad}),null);
  assert.deepEqual(active,prior);
}
for(const bad of [{kind:'roster'},{archive:{}},{name:'换名'},{gameCode:'别的阵容'},{strategyKey:'f'.repeat(64)},
  {strategyGuide:{core:'新正文'}},{strategyGuide:{core:'新正文',mid:'保留',unknown:'错误字段'}},
  {strategyGuide:{core:'新正文',mid:'保留',late:42}},{strategySync:{detail:10}},
  {strategySync:{detail:12,unknown:1}},{strategySync:{detail:'12'}},{strategySync:null},
  {strategySync:{detail:12,checked:-6}},{conditions:[{value:'1',type:'hex'}]},
  {steps:[{peopleNum:6,builds:[{sampleCount:0}]}]},
  {heroes:two.heroes.map(h=>({...h,position:'2,1'}))},{heroes:[...two.heroes].reverse()}]){
  assert.equal(sync.guides({...patch,changes:[delta(one),{...delta(two),...bad}]}),null);
  assert.deepEqual(active,prior,'a bad second row cannot leak the first edit');
}
assert.equal(dataRenders,before);
const changed=sync.guides(patch);
assert.deepEqual(changed,[one,two]);
assert.equal(active.comps,teams);
assert.equal(active.comps[0],one);
assert.equal(one.heroes,heroes);
assert.equal(one.steps,steps);
assert.equal(two.strategyGuide.mid,'留前排对子');
assert.deepEqual(three,prior.comps[2]);
assert.equal(active.updated,patch.updated);
assert.equal(active.asOf,patch.asOf);
assert.equal(dataRenders,before+1);
assert.equal(settings['aria-busy'],'true');
assert.equal($('#syncProgress').textContent,'正在补齐攻略 2 / 32');
assert.equal($('#diagramStatus').textContent,'正在补齐攻略 2 / 32');
assert.equal(sync.guides(clone),null,'a previous batch cannot roll back the library');
assert.equal(dataRenders,before+1);
sync.progress('');
assert.equal($('#syncProgress').textContent,icons.detail);
assert.equal(settings['aria-busy'],'false');
assert.ok(!diagram.disabled&&!settings.disabled);
console.log('PASS • 攻略批次先全量核对再落地，保留阵容引用、同步步骤、图标和手动补载状态');
