'use strict';
// Use the real selection, coach, action and timing modules. The platform is
// stubbed so no profile, timer, network or match recording is needed.
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm');
const rounds=require('./rounds.cjs');
const core=file=>require('../ui/'+file);
const M=core('mains'),db=structuredClone(rounds.db);
const noop=()=>{},empty=()=>({units:[],shop:[],traits:{}});
const fields={autoScout:{checked:true},hudEnabled:{checked:true},fieldMarks:{checked:true},matchLog:{checked:true}};
const calls=[],sent=[],finishes=[],clicks=[],toggles=[];
db.provider='datatft';
const team=db.comps[0];
Object.assign(team,{compId:'71',kind:'guide',strategyKey:'a'.repeat(64),
  strategyGuide:{core:'后排主力',open:'有成装再考虑',early:'前期直接上人口',mid:'中期追主力',late:'后期直接刷新'}});
db.comps.push({...structuredClone(team),compId:'72',strategyKey:'b'.repeat(64),strategyGuide:{late:'另一套后期说明'}});
let fixed='71',serial=0;
const context=vm.createContext({
  db,E:core('engine'),Engine:core('engine'),Season:core('season'),Tempo:core('tempo'),Playbook:core('playbook'),
  Smeech:core('smeech'),Synergy:core('synergy'),Outlook:core('outlook'),TeamChoice:core('team-choice'),
  Timeline:{clear:noop,observe:noop,idle:noop,stale:noop,usage:noop,local:noop,begin:noop,invalidate:noop,
    waiting:noop,failure:noop,finish:s=>finishes.push(s)},Lineup:{find:id=>db.comps.find(c=>c.compId===id),release:noop},
  Journal:{interrupt:noop,track:noop,observe:noop,token:noop},Mains:{stamp:M.stamp,reset:noop,pinned:c=>c?.compId===fixed},
  Notebook:{match:()=>[],recall:()=>''},Settings:{goal:'balance'},TargetScan:{pending:false,cancel:noop},
  AIProfiles:{load:noop},Sounds:{stopSalute:noop,locked:noop},Guide:{open:noop,followTarget:noop},toast:noop,
  document:{addEventListener:(type,fn)=>{if(type==='click')clicks.push(fn);if(type==='toggle')toggles.push(fn)}},
  $:selector=>fields[selector.slice(1)],dialog:{open:false},short:s=>s,
  clearTimeout:noop,setTimeout:noop,manual:empty(),excluded:empty(),live:true,mismatch:false,source:'live',
  lastBoard:'',signal:'',heroes:Object.fromEntries(db.heroes.map(h=>[h.id,h])),items:{},auto:empty(),state:null,TextEncoder,
  native:{core:{invoke:async(method,{msg})=>{assert.equal(method,'dispatch');calls.push(msg)}}},
  send:(type,data)=>sent.push({type,data}),tab:'live',render:()=>paint(),SeasonBook:core('season-book')
});
const coach=vm.runInContext(['scout','scout-cells','coach'].map(name=>
  fs.readFileSync(require.resolve('../ui/'+name+'.js'),'utf8')).join('\n')+'\nCoach',context);
function paint(){
  if(!context.state)return;
  const b=coach.merge({...empty(),units:[...context.auto.units],shop:[...context.auto.shop]});
  const pool=M.decide(db,b,db.comps,fixed,db.comps.find(c=>c.compId===b.lock));
  coach.update(b,pool.rows);
  return coach.current();
}
function read(round='4-2',key='buy',options={}){
  const b=rounds.turn(key,{round,hp:30,gold:49,shopComplete:true,shop:['4558'],timer:16,bench:[],...options}).b;
  const frame={...b,match:true,width:2560,height:1440,pieces:b.pieces.map(([name,slot,star,x,y,confidence])=>
    ({name,slot,star,x,y,confidence}))};
  coach.advance({source:'live',serial:++serial,frame});
  context.state=context.E.stabilize(context.state,frame,Date.now());
  context.auto=context.state.board;return paint();
}
const asks=()=>calls.filter(m=>m.type==='ask');
const cancel=()=>calls.filter(m=>m.type==='cancelCoach');
const reply=request=>coach.receive('coachReply',{request:request.request,review:{action:'buy',marker:'linked'},
  text:'拿下凯尔 · 4 金\n已核验本店来牌',tools:['mark_shop'],mark:{kind:'shop',id:'4558'},calls:1});
function reset(){
  context.state=null;context.auto=empty();coach.reset();calls.length=sent.length=finishes.length=0;
}
// A normal trait suggestion can exist without a champion unlock. Neither
// side has an id, so it must not turn into an anonymous task in the timeline.
{
  const season=context.Season;
  context.Season={...season,focus:()=>undefined,
    synergies:(...args)=>({...season.synergies(...args),goal:undefined,hint:'待找 · 莉莉娅，开 K/DA'})};
  const local=read();
  assert.ok(local.synergy.hint);
  assert.equal(local.task,null);
  context.Season=season;
  reset();
}
const original=read();
assert.equal(original.context.lock,'71');
coach.select('72',false,true);
assert.equal(coach.current().context.lock,'72');
assert.equal(coach.current().context.candidates[0].id,'72');
reset();fixed='';
const auto=read();
assert.equal(auto.context.lock,'');
assert.equal(auto.context.candidates[0].id,auto.r.c.compId);
reset();fixed='71';
coach.receive('coachConfig',{profileId:'fake',enabled:true});
{
  const first=read(),request=asks()[0];
  assert.equal(request.context.lock,'71');
  assert.doesNotMatch(JSON.stringify(request),/另一套后期说明|后排主力|后期直接刷新|strategyGuide/);
  const old=team.strategyGuide.late;
  team.strategyGuide.mid='非当前阶段仅改文字';
  team.strategySync={checked:123};
  db.comps[1].strategyGuide.late='其他阵容的文字改动';
  assert.equal(paint().signature,first.signature);
  assert.equal(cancel().length,0);
  team.strategyGuide.late='同补丁后期攻略发生更新';
  db.comps=structuredClone(db.comps);
  const next=paint();
  assert.notEqual(first.signature,next.signature);
  assert.equal(first.reviewKey,next.reviewKey);
  assert.equal(cancel().length,1);
  db.comps[0].strategyGuide.late=old;
  assert.notEqual(paint().signature,first.signature);
  reply(request);
  assert.equal(finishes.length,0);
  assert.equal(coach.currentMark(),undefined);
  assert.equal(asks().length,1);
  assert.equal(sent.filter(m=>m.type==='matchOutcome').at(-1).data.status,'stale');
  read('4-3');
  assert.equal(asks().length,2,'a genuine new turn can still ask');
}
reset();
{
  read();
  reply(asks()[0]);
  assert.equal(coach.currentMark()?.id,'4558');
  assert.equal(coach.overlayPlan()?.mark?.kind,'shop');
  const count=finishes.length;
  db.comps[0].strategyGuide.core='中后期核心思路发生改动';
  paint();
  assert.equal(coach.currentMark(),undefined);
  assert.equal(coach.overlayPlan()?.mark,undefined);
  assert.equal(finishes.length,count);
  assert.equal(asks().length,1);
  assert.doesNotMatch(JSON.stringify(sent),/另一套后期说明|后排主力|同补丁后期攻略|中后期核心思路/);
}
console.log('PASS • 同补丁只撤回本阵容当前阶段的旧答复和标记，文案更新不触发付费');
reset();
{
  // Use the production event router. The editor, imported picture and
  // current list stay open even when the local knowledge index is ready.
  const app=fs.readFileSync(require.resolve('../ui/app.js'),'utf8');
  const sync=fs.readFileSync(require.resolve('../ui/library-sync.js'),'utf8');
  const before=context.render,preview={image:'打开的一图流'},editor={title:'未保存的本机策略'};
  const overlays=[],refreshed=[],buttons=new Map(db.comps.map(c=>[c.compId,{caption:'详情'}]));
  let renders=0,notebooks=0;
  Object.assign(db,{updated:'2027-01-01T10:00:00+08:00',asOf:110,catalogAsset:'catalog-19'});
  Object.assign(context,{Poster:{receive:()=>false,preview},Studio:{receive:()=>false,editor},num:String,
    render:()=>{renders++;return paint();},Actions:{set:(el,glyph,label,caption)=>{el.caption=caption;}},
    $$:key=>key==='#list article[data-comp]'?[...buttons].map(([comp,el])=>({dataset:{comp},querySelector:()=>el})):[],
    tab:'library'});
  for(const name of ['source','syncProgress','progress','dataStatus','sync','syncIssue','dataPane','aiPane','guideBook','sourceBook']){
    fields[name]={hidden:true,setAttribute:noop};
  }
  fields.aiPane.hidden=false;
  Object.assign(context.Notebook,{paint:()=>notebooks++});
  Object.assign(context.Settings,{visible:()=>true,refreshData:()=>refreshed.push('settings')});
  Object.assign(context.Guide,{active:()=>false,guidesChanged:(rows,d)=>overlays.push([rows,d])});
  const receive=vm.runInContext([sync,app.slice(app.indexOf('function guideChanges('),app.indexOf('function paintTeams(')),
    app.slice(app.indexOf('function receive(msg)'),app.indexOf('LibrarySync.init();')),'receive'].join('\n'),context);
  const current=read(),started=asks()[0];
  const event=(type,data)=>receive({type,data});
  const change=(i,key,value)=>({...structuredClone(db.comps[i]),
    strategyGuide:{...db.comps[i].strategyGuide,[key]:value},strategySync:{detail:111,checked:130}});
  const sendBatch=changes=>event('libraryGuides',{provider:db.provider,set:db.set,version:db.version,
    catalogAsset:db.catalogAsset,asOf:db.asOf+1,baseUpdated:db.updated,
    updated:new Date(Date.parse(db.updated)+1000).toISOString(),changes});
  const summary={version:db.version,count:1,entries:[{source:'运营参考',id:'71',title:'新资料'}]};
  event('knowledge',{...summary,version:'old'});
  assert.equal(coach.guides().length,0);
  event('knowledge',summary);
  assert.equal(coach.guides().length,1);
  assert.equal(notebooks,0,'an open personal strategy editor is independent of public records');
  assert.equal(renders,0);
  assert.equal(coach.current(),current);
  const initialSent=sent.length;
  event('progress','正在补齐攻略 2 / 32');
  sendBatch([change(1,'late','不同阵容的更新')]);
  assert.equal(buttons.get('72').caption,'攻略');
  assert.equal(buttons.get('71').caption,'详情');
  assert.equal(coach.current(),current);
  assert.equal(sent.length,initialSent);
  sendBatch([change(0,'early','与后期无关的文字')]);
  assert.equal(coach.current(),current);
  assert.equal(cancel().length,0);
  assert.equal(sent.length,initialSent);
  sendBatch([change(0,'late','当前阶段新攻略')]);
  assert.notEqual(coach.current().signature,current.signature);
  assert.equal(coach.current().reviewKey,current.reviewKey);
  assert.equal(cancel().length,1);
  assert.equal(renders,0);
  assert.equal(notebooks,0);
  assert.equal(context.Poster.preview,preview);
  assert.equal(context.Studio.editor,editor);
  assert.equal(overlays.length,3);
  assert.equal(overlays.at(-1)[0][0],db.comps[0]);
  assert.equal(overlays.at(-1)[1],false);
  assert.equal(refreshed.length,0);
  assert.equal(fields.syncProgress.textContent,'正在补齐攻略 2 / 32');
  assert.ok(fields.sync.disabled);
  event('syncIssue',{message:'正在释放同步资源'});
  assert.equal(fields.syncProgress.textContent,'正在补齐攻略 2 / 32');
  assert.ok(fields.sync.disabled,'native progress owns the lock until its final empty event');
  event('progress','');
  assert.ok(!fields.sync.disabled);
  reply(started);
  assert.equal(renders,0,'a reply canceled by guide sync must not put the list back at the top');
  assert.equal(coach.currentMark(),undefined);
  assert.equal(asks().length,1);
  assert.equal(finishes.length,0);
  assert.doesNotMatch(JSON.stringify(calls),/不同阵容的更新|与后期无关的文字|当前阶段新攻略|未保存的本机策略/);
  // The guide section is paged by the local index. A fresh summary should
  // replace changed guide text without resetting other previously read pages.
  const kind=context.SeasonBook.guideSource;
  function section(source,count){
    const el={dataset:{section:source,count:String(count)},matches:()=>true,open:false,
      querySelector:s=>s==='.sectionRows'?el.list:null,insertAdjacentHTML:noop};
    el.list={childElementCount:0,replaceWith:prior=>{el.list=prior},insertAdjacentHTML:(_,html)=>{
      el.list.childElementCount+=html.split('class="sourceRow"').length-1;
    }};
    return el;
  }
  fields.sourceBook.hidden=false;
  fields.bookCount={};fields.bookVersion={};fields.lookup={value:''};fields.settingsBody={scrollTop:200};
  fields.lookupHits={children:[],set innerHTML(_){this.children=[section(kind,32),section('装备',90)]}};
  context.esc=String;
  context.$$=s=>s==='#lookupHits details[data-section]'?fields.lookupHits.children:[];
  const indexed={version:db.version,count:122,entries:[],counts:{[kind]:32,'装备':90}};
  event('knowledge',indexed);
  const [guides,items]=fields.lookupHits.children;
  for(const section of [guides,items]){section.open=true;section.list.childElementCount=32;}
  event('knowledge',indexed);
  const [fresh,untouched]=fields.lookupHits.children;
  assert.ok(fresh.open&&untouched.open);
  assert.equal(untouched.list,items.list);
  assert.equal(fresh.list.childElementCount,0);
  for(const listener of toggles)listener({target:fresh});
  const nextPage=()=>sent.filter(m=>m.type==='lookup').at(-1).data;
  const first=nextPage();
  assert.equal(first.offset,0);
  const page={version:db.version,query:'',rows:Array(16).fill({title:'队伍',source:kind,body:'前期　新的过渡'})};
  event('results',{...page,...first,request:first.request-1});
  assert.equal(fresh.list.childElementCount,0);
  event('results',{...page,...first});
  assert.equal(nextPage().offset,16);
  event('results',{...page,...nextPage()});
  assert.equal(fresh.list.childElementCount,32);
  assert.equal(fields.settingsBody.scrollTop,200);
  assert.equal(asks().length,1);
  assert.equal(renders,0);
  read('4-3');
  assert.equal(asks().length,2);
  context.render=before;context.tab='live';context.Settings.visible=()=>false;
  console.log('PASS • 分批加载只更新攻略按钮与当前阶段，保留编辑、导图、已有棋盘和知识库个人区');
}
reset();
{
  const invest=()=>read('2-3','early',{hp:83,gold:69,augmentIcons:[['30009']],shop:['3566']});
  assert.ok(invest().b.funds.checking);
  const bank=invest();
  assert.equal(bank.b.funds.protect,80);
  assert.equal(coach.overlayPlan().hud.pace.kind,'bank');
  assert.equal(coach.overlayPlan().hud.pace.at,80);
  assert.ok(!bank.context.timing.level&&!bank.context.timing.max&&!bank.context.buyable.length);
  assert.equal(asks().length,0);
  const active=bank.signature;
  db.comps[0].strategyGuide.core='中后期仅变核心不影响前期';
  assert.equal(paint().signature,active);
  db.comps[0].strategyGuide.open='开局仅在有装备时再升人口';
  assert.notEqual(paint().signature,active);
  assert.equal(asks().length,0);
  read('4-1','buy',{hp:61,gold:69,shop:[]});
  const hurt=read('4-2','buy',{hp:28,gold:69});
  assert.equal(hurt.route.situation.damage,33);
  assert.ok(hurt.route.situation.danger);
  assert.equal(hurt.b.funds.protect,80);
  assert.ok(!hurt.context.timing.level&&!hurt.context.timing.max&&!hurt.context.buyable.length);
  assert.ok(!core('playbook').boardMarks(db,hurt).some(m=>m.kind==='shop'));
  assert.equal(coach.overlayPlan().hud.pace.at,80);
}
reset();
{
  context.Settings.goal='safe';
  const compare=()=>read('5-2','pair',{hp:30,gold:62,shop:[],bench:rounds.sample.rounds.pair.bench});
  const first=compare();
  assert.ok(first.context.plans);
  assert.equal(asks().length,1);
  assert.ok(!asks()[0].context.marks);
  coach.receive('coachReply',{request:asks()[0].request,review:{action:'level'},
    text:'升到 9 级 · 约 12 金\n确认人口后再补牌',tools:['compare_plans'],calls:1});
  const hud=coach.overlayPlan();
  assert.equal(hud.hud.pace.fill,'5557');
  assert.equal(hud.deployCell,undefined);
  assert.equal(hud.mark,undefined);
}
console.log('PASS • 攻略与投资保护冲突、危险掉血、分支切换时复核预算与浮层权限');
reset();
context.Settings.goal='balance';
Object.assign(db.hex,{'10830':'他是电 他是光','10816':'又蹦又唱'});
const special={...structuredClone(db.comps[0]),compId:'73',gameCode:'ABCDEFGH',name:'专属强化阵容',
  conditions:[{type:'hex',value:'10830'}]};
db.comps.push(special);
const fromShare=()=>coach.select(context.E.resolveCode('ABCDEFGH',db).team.compId,true,true);
function waiting(slot=0){
  const p=coach.current(),hud=coach.overlayPlan();
  assert.equal(p.b.lock,'73');
  assert.equal(p.awaitingHex?.slot,slot);
  assert.match(p.primary,/他是电 他是光/);
  assert.equal(p.r.offer,null);
  assert.equal(p.context.buyable.length,0);
  assert.equal(hud.step,p.primary);
  assert.equal(hud.waitingForHex,true);
  assert.equal(hud.targets.length,0);
  assert.equal(hud.hints.length,0);
  assert.equal(hud.fieldMarks,false);
  assert.equal(hud.rollHold,true);
  for(const key of ['watchIds','rollScope','hud','mark','deployCell','markRequest'])assert.equal(hud[key],undefined);
  assert.equal(coach.currentMark(),undefined);
  assert.equal(p.picks.length,slot?1:0);
}
async function click(action,id,isConnected=true,required){
  const el={isConnected,dataset:{coach:action,id,required},closest:()=>false};
  for(const fn of clicks)await fn({target:{closest:s=>s==='[data-coach]'?el:null}});
}
const take=(id,connected=true,key=coach.current().awaitingHex?.panelKey)=>click('take',id,connected,key);
async function gated(){
  read();
  const started=asks()[0];
  fromShare();
  waiting();
  assert.equal(cancel().length,1);
  reply(started);
  assert.equal(finishes.length,0);
  waiting();
  special.strategyGuide.late='来牌直接搜到底';
  read('4-3','buy',{hp:12,gold:80,choices:['10816','','30009']});
  waiting();
  read('4-3','buy',{choices:['10830','','10830']});
  waiting();
  read('4-3','buy',{choices:['10816','','10830']});
  waiting(3);
  const priorKey=coach.current().awaitingHex.panelKey;
  assert.equal(coach.current().picks[0].i,2);
  await take('10816');
  await take('10830',false);
  waiting(3);
  context.state.time-=7000;
  await take('10830');
  assert.deepEqual([...coach.current().b.augments],[]);
  read('4-3');
  await take('10830',true,priorKey);
  waiting();
  assert.equal(asks().length,1,'waiting cannot start paid reviews');
  read('4-3','buy',{choices:['10830','','10816']});
  await take('10830',true,priorKey);
  waiting(1);
  await take('10830');
  assert.ok(coach.current().b.augments.includes('10830'));
  read('4-3');
  assert.equal(coach.current().awaitingHex,undefined);
  assert.equal(asks().length,2);
  assert.equal(asks().at(-1).context.lock,'73');
  const stale=asks().at(-1);
  reset();
  fromShare();
  read();
  waiting();
  reply(stale);
  waiting();
  const icons=()=>read('4-2','buy',{augmentIcons:[['10830']]});
  icons();
  waiting();
  assert.equal(asks().length,0);
  assert.equal(icons().awaitingHex,undefined);
  assert.equal(asks().length,1);
  assert.equal(asks()[0].context.lock,'73');
  reply(asks()[0]);
  assert.equal(coach.currentMark()?.id,'4558');
  await click('dropHex','10830');
  waiting();
  fields.chosenHex={value:'他是电'};
  await click('addHex');
  waiting();
  fields.chosenHex.value=db.hex['10830'];
  await click('addHex');
  assert.equal(coach.current().awaitingHex,undefined);
  assert.equal(coach.currentMark(),undefined,'correcting the pick does not restore an outdated model action');
  reset();
  fromShare();
  const shared=()=>read('4-2','buy',{augmentIcons:[['10830','10816']]});
  shared();
  shared();
  waiting();
  assert.equal(coach.current().b.uncertainHex.length,1);
  assert.equal(asks().length,0);
  await click('take','10830');
  assert.equal(coach.current().awaitingHex,undefined,'the player may still disambiguate a verified shared icon');
  assert.ok(coach.current().b.augments.includes('10830'));
  read();
  assert.ok(asks().at(-1).context.marks?.some(m=>m.kind==='shop'&&m.id==='4558'),
    'confirming a shared icon outside three choices must not leave a manual candidate override');
  reset();
  fromShare();
  read();
  waiting();
  coach.select('71',false,true);
  assert.equal(coach.current().awaitingHex,undefined);
  assert.equal(asks().length,1);
  reset();
  read();
  const targets=()=>sent.filter(m=>m.type==='targets').at(-1).data;
  const before=targets();
  coach.receive('shopDirty','');
  fromShare();
  const retire=targets();
  assert.equal(retire.serial,before.serial);
  assert.ok(retire.targetOrder>before.targetOrder);
  assert.equal(retire.waitingForHex,true);
  assert.equal(retire.targets.length,0);
  assert.equal(retire.fieldMarks,false);
  assert.equal(retire.step,undefined);
  assert.equal(coach.overlayPlan(),undefined);
  read();
  waiting();
  assert.ok(targets().targetOrder>retire.targetOrder);
  assert.ok(targets().serial>retire.serial);
  console.log('PASS • 专属强化待核对时保留目标，撤销付费复核、买牌标和快读提示，仅原位选择或跨帧确认后恢复');
}
gated().catch(error=>{console.error(error);process.exitCode=1;});
