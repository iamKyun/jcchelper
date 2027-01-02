'use strict';
// Synthetic season data only. Exercise the real editor and file queue with
// an in-memory form, without ever opening a game window or user profile.
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm');
const F=require('../ui/formation'),Poster=require('../ui/poster-draft');
const db={set:23,version:'23.1a',heroes:[...'甲乙丙丁戊己庚辛壬癸'].map((name,i)=>({
  id:String(i+11),name,price:1,traits:['护卫']
})),items:[{id:'51',name:'剑'},{id:'52',name:'盾'}]};
const ids=n=>db.heroes.slice(0,n).map(h=>h.id);
const list=level=>({level,ids:ids(level)});
const lookup=rows=>Object.fromEntries(rows.map(h=>[h.id,h]));
const final={index:2,level:8,carry:'12',slots:ids(8).map((id,i)=>
  [id,i<4?1:4,i%4+1,i===1?3:0,i===1?['51','51','52']:[]])};
const source={title:'护卫乙',boards:[final],warnings:['第 3 行第 5 列未确认，已留空。'],
  lineups:[list(6),list(4)],extras:[list(10),list(9)]};
const read=(changes={},catalogue=db)=>Poster.read({...source,...changes},catalogue);
const clone=structuredClone;
{
  const catalog={set:19,version:'19.2d',heroes:[{id:'5550',name:'阿卡丽·K/DA'},{id:'5551',name:'阿卡丽·真实伤害'}],items:[]};
  const mixed={index:2,level:8,carry:'5550',slots:[['5550',1,1,2,[]],['5551',1,2,2,[]]]};
  const data={title:'主力',boards:[mixed]};
  assert.throws(()=>Poster.read(data,catalog),/不能同时上场/);
  assert.equal(Poster.read(data,{...catalog,set:20}).boards[2].slots.length,2);
  const stages=[{...mixed,index:1,level:7,carry:'5551',slots:mixed.slots.slice(1)},{...mixed,slots:mixed.slots.slice(0,1)}];
  assert.ok(Poster.read({...data,boards:stages},catalog).boards[1]);
}
const draft=read({notes:'NEVER_SAVE',raw:'NEVER_SAVE',picture:'NEVER_SAVE'});
assert.deepEqual(draft.boards.slice(0,2),[null,null]);
assert.ok(F.valid(draft.boards[2],2,lookup(db.heroes),lookup(db.items)));
assert.deepEqual(F.wire(draft.boards[2]),final);
assert.deepEqual(draft.extras,[list(9),list(10)]);
assert.deepEqual(draft.lineups,[list(4),list(6)]);
assert.deepEqual(draft.additions,['9 级补壬','10 级再补癸']);
const incomplete=read({boards:[{...final,slots:final.slots.slice(0,-1)}]});
assert.deepEqual(incomplete.additions,[]);
assert.equal(incomplete.extras.length,2);
assert.deepEqual(read({incomplete:true}).additions,[]);
const missing=[[2,4],[3,6]],flagged=read({unconfirmed:missing});
assert.deepEqual(flagged.unconfirmed,missing);
assert.notEqual(flagged.unconfirmed[0],missing[0]);
assert.equal(flagged.incomplete,true);
assert.deepEqual(flagged.additions,[]);
assert.deepEqual(F.wire(flagged.boards[2]),final);
const corrected=Poster.correct(flagged,1,'20',db);
assert.deepEqual(Poster.positions(corrected),missing);
assert.deepEqual(corrected.unconfirmed,[[2,4]]);
assert.deepEqual(F.wire(corrected.boards[2]).slots.at(-1),['20',3,6,0,[]]);
assert.deepEqual(F.wire(flagged.boards[2]),final);
assert.throws(()=>Poster.correct(corrected,0,'20',db),/重复/);
assert.throws(()=>Poster.correct(corrected,0,'99',db),/无法/);
assert.throws(()=>Poster.correct(corrected,2,'19',db),/位置/);
assert.throws(()=>Poster.correct(corrected,0,'19',{...db,set:36}),/赛季/);
const completed=Poster.correct(corrected,0,'19',db);
assert.equal(completed.incomplete,true);
assert.deepEqual(completed.unconfirmed,[]);
assert.deepEqual(completed.additions,[]);
assert.deepEqual(corrected.extras,[list(10)]);
assert.deepEqual(completed.extras,[]);
assert.deepEqual(Poster.correct(corrected,1,'',db),flagged);
assert.throws(()=>Poster.correct(read(),0,'20',db),/位置/);
for(const unconfirmed of [[[1,1]],[[4,0]],[[2,8]],[[1.5,3]],[[2,3],[2,3]],[[2,3,'12']],['12']]){
  assert.throws(()=>read({unconfirmed}),/待核对/);
}
assert.deepEqual(read({extras:[{level:9,ids:ids(10).slice(1)},list(10)]}).additions,[]);
assert.deepEqual(read({extras:[list(10)]}).additions,['10 级补壬、癸']);
assert.match(draft.notes,/前期 4 级 · 甲、乙、丙、丁\n前期 6 级.*\n9 级备选.*壬\n10 级备选.*癸$/);
assert.doesNotMatch(JSON.stringify(draft),/NEVER_SAVE/);
const early={index:0,level:4,carry:null,slots:[['18',4,7,0,[]]]};
const partial=read({boards:[final,early],extras:undefined,lineups:undefined});
assert.deepEqual(F.wire(partial.boards[0]),early);
assert.equal(partial.boards[1],null);
assert.equal(partial.notes,'');
const copy=clone(source),independent=Poster.read(copy,db);
copy.boards[0].slots[1][4].pop();copy.lineups[1].ids.pop();copy.extras[0].ids.pop();
assert.deepEqual(independent,draft);
// A different activation level is legal. A higher-level list must still be
// larger than the actual occupied board and lower-level notes strictly smaller.
assert.equal(read({boards:[{...final,level:7}]}).boards[2].population,8);
const board=changes=>({boards:[{...final,...changes}]});
const slot=(...first)=>board({slots:[first,...final.slots.slice(1)]});
for(const bad of [
  {set:24},{version:'23.1b'},{title:'<b>乙</b>'},{title:'甲https://test.invalid'},
  {warnings:['https://test.invalid']},{warnings:[{}]},{warnings:['甲\n乙']},
  {boards:[]},{boards:[early]},{boards:[final,final]},{boards:[final,{...early,level:8}]},
  board({slots:[]}),board({slots:[null]}),board({index:3}),board({level:13}),board({level:0}),
  board({carry:'19'}),board({carry:12}),board({carry:undefined}),slot('12',1,1,1,[]),
  slot('11',1,2,1,[]),slot('11',0,1,1,[]),slot('11',1,8,1,[]),slot('11',1.5,1,1,[]),
  slot(11,1,1,1,[]),slot('999',1,1,1,[]),slot('11',1,1,4,[]),slot('11',1,1,'2',[]),
  slot('11',1,1,['51'],1),slot('11',1,1,1),slot('11',1,1,1,['11']),slot('11',1,1,1,[51]),
  slot('11',1,1,1,[['51','剑']]),slot('11',1,1,1,['51','51','51','51']),
  {extras:[list(8)]},{extras:[list(13)]},{extras:[list(9),list(9)]},{extras:[{level:9,ids:ids(8)}]},
  {extras:[{level:9,ids:[...ids(8),'11']}]},{lineups:[list(8)]},{lineups:[list(5),list(5)]},
  {lineups:[{level:4,ids:['11','12','13','99']}]},{...board({level:7}),extras:[list(8)]},
  {...board({level:9}),extras:[],lineups:[list(8)]}
])assert.throws(()=>read(bad),/[\u4e00-\u9fff]/);
for(const kind of ['heroes','items']){
  const broken={...db,[kind]:db[kind].concat(db[kind][0])};
  assert.throws(()=>read({},broken),/核对|本季/);
}

async function editor(){
  const writes=[],actions=[],nodes=new Map(),noop=()=>{},errors=[];
  let write=()=>{},shown=0,opens=0,paints=0;
  function $(key){
    if(!nodes.has(key))nodes.set(key,{
      value:'',dataset:{},options:[{}],listeners:[],classList:{remove:noop,toggle:noop},
      addEventListener(type,fn){if(type==='beforetoggle')this.listeners.push(fn);},
      showPopover(){opens++;this.open=true;},
      hidePopover(){this.open=false;for(const fn of this.listeners)fn({newState:'closed'});},
      querySelector:$,setAttribute:noop,replaceChildren:noop
    });
    return nodes.get(key);
  }
  const fields=[{dataset:{note:'我的备注'},value:''}];
  const $$=selector=>selector==='#rosterFields textarea'?fields:[];
  const target={compId:'imported'},main={has:()=>false,change:(...args)=>actions.push(args)};
  const ctx=vm.createContext({
    $, $$,db:clone(db),heroes:lookup(db.heroes),items:lookup(db.items),traitMap:{},
    tab:'live',mismatch:false,window:{addEventListener:noop},crypto:{randomUUID:()=>'demo'},
    E:require('../ui/engine'),SeasonRules:require('../ui/season-rules'),structuredClone,esc:String,
    image:()=>'',icon:()=>'',accent:[],Actions:{button:()=>'',set:noop},Studio:{reset:noop,cancel:noop},
    Lineup:{custom:target,useRoster:()=>actions.push('lock')},boardNow:()=>({lock:'imported'}),
    Mains:main,Notebook:{invalidate:noop},Motion:{pulse:noop},Sounds:{play:noop},toast:noop,render:noop,
    renderList:()=>paints++,showSavedRoster:id=>{assert.equal(id,writes.at(-1).seasons[db.set].records[0].id);shown++;}
  });
  for(const f of ['formation','poster-draft','roster-file','roster'])
    vm.runInContext(fs.readFileSync(require.resolve('../ui/'+f+'.js'),'utf8'),ctx);
  const [file,roster]=vm.runInContext('[RosterFile,Roster]',ctx);
  await file.open(async(command,args)=>{
    if(command==='read_rosters')return {revision:1,data:{schema:1,seasons:{}}};
    assert.equal(command,'write_rosters');writes.push(clone(args.data));await write();return writes.length+1;
  },{setItem:noop},error=>{errors.push(error);roster.load();});
  roster.load();roster.init();
  const form=$('#rosterForm'),submit=()=>form.onsubmit({preventDefault:noop,submitter:$('#rosterSave')});
  const start=clone(draft);
  assert.throws(()=>roster.editPoster({...start,version:'23.1b'}),/版本/);
  assert.ok(roster.editPoster(start));
  assert.ok(form.open&&!$('#rosterMain').checked&&$('#rosterApply').hidden);
  assert.equal($('#rosterTitle').value,source.title);
  assert.equal($('#rosterLevel').value,8);
  assert.equal(fields[0].value,draft.notes);
  assert.deepEqual(clone(roster.snapshot()).boards.map(b=>b.slots.length),[0,0,8]);
  assert.throws(()=>roster.editPoster(start),/编辑/);
  await assert.rejects(roster.savePoster(start),/编辑/);
  start.boards[2].slots[1].items.length=0;
  assert.deepEqual(clone(roster.snapshot()).boards[2],final);
  $('#rosterClose').onclick();
  assert.equal(roster.snapshot(),undefined);
  assert.equal(writes.length,0);
  assert.equal(roster.count,0);
  roster.editPoster(draft);
  ctx.db.version='23.1b';
  await submit();
  assert.equal(writes.length,0);
  $('#rosterClose').onclick();ctx.db.version=db.version;
  roster.editPoster({...draft,notes:'NEVER_SAVE',id:'old-id',use:true});
  assert.equal(fields[0].value,draft.notes);
  assert.equal(writes.length,0);
  assert.deepEqual(actions,[]);
  $('#rosterTitle').value='我的护卫';
  ctx.tab='library';
  await submit();
  assert.equal(shown,1);
  assert.equal(writes.length,1);
  const rows=writes[0].seasons[db.set].records;
  assert.equal(rows.length,1);
  const row=rows[0];
  assert.equal(row.id,'mine-demo');
  assert.equal(row.title,'我的护卫');
  assert.equal(row.notes['我的备注'],draft.notes);
  assert.deepEqual(Object.keys(row.boards),['2']);
  assert.equal(row.units.length,8);
  assert.equal(row.units[0][0],'12');
  assert.deepEqual(row.loadouts['12'],['51','51','52']);
  assert.deepEqual(F.wire(row.boards[2]),final);
  assert.doesNotMatch(JSON.stringify(row),/NEVER_SAVE|警告|未确认|lineups|extras/);
  assert.equal(roster.count,1);
  assert.equal(ctx.Lineup.custom,target);
  assert.deepEqual(actions,[]);
  assert.equal(form.open,false);

  // Direct save uses the same record as manual submission, with a new ID.
  // Preview data may not inject archive metadata, hidden boards or raw notes.
  const before=opens,painted=paints;
  const direct={...clone(draft),id:row.id,title:row.title,notes:'NEVER_SAVE',
    favorite:true,pinned:true,active:target,base:row,use:true,proposal:{sources:['NEVER_SAVE']}};
  await assert.rejects(roster.savePoster(direct),/编号冲突/);
  assert.equal(writes.length,1);
  let uuid=0;
  ctx.crypto.randomUUID=()=>String(++uuid);
  const both=await Promise.all([roster.savePoster(direct),roster.savePoster(direct)]);
  assert.deepEqual(both,['mine-1','mine-1']);
  assert.equal(await roster.savePoster(direct),'mine-1');
  assert.equal(writes.length,2);
  const [fresh,prior]=writes[1].seasons[db.set].records;
  assert.deepEqual(prior,row);
  assert.equal(fresh.id,'mine-1');
  assert.deepEqual({...fresh,id:row.id,updated:row.updated},row);
  assert.equal(opens,before);
  assert.equal(paints,painted);
  assert.equal(shown,1);
  assert.equal(roster.snapshot(),undefined);
  assert.equal(ctx.Lineup.custom,target);
  assert.deepEqual(actions,[]);

  const noCarry=read({boards:[early,{...final,carry:null}],lineups:[],extras:[]});
  const gate=()=>{let done;const promise=new Promise(resolve=>{done=resolve;});write=()=>promise;return done;};
  const release=gate();
  const saving=roster.savePoster(noCarry);
  assert.equal(file.pending,true);
  // A second preview waiting on an earlier write must validate the season
  // when its turn arrives, even if it was valid at click time.
  const stale=roster.savePoster(clone(draft));
  ctx.db.version='23.1b';
  release();
  assert.equal(await saving,'mine-2');
  await assert.rejects(stale,/版本/);
  assert.equal(file.pending,false);
  ctx.db.version=db.version;
  assert.equal(writes.length,3);
  const bare=writes[2].seasons[db.set].records[0];
  assert.equal(bare.carry,null);
  assert.equal(bare.boards[2].carry,null);
  assert.deepEqual(bare.notes,{});
  assert.deepEqual(Object.keys(bare.boards),['0','2']);
  assert.deepEqual(F.wire(bare.boards[0]),early);
  assert.ok(roster.find(bare.id).heroes.every(h=>!h.isCarry));
  const wrong=clone(draft);
  wrong.boards[2].slots[0].name='过期的形态';
  const zero=clone(draft);zero.boards[2].level=0;
  for(const candidate of [wrong,zero,{...draft,set:22},{...draft,version:'old'},{...draft,extras:[list(8)]}]){
    await assert.rejects(roster.savePoster(candidate),/重新识别|等级|名单/);
  }
  assert.equal(writes.length,3);
  assert.equal(opens,before);
  assert.equal(paints,painted);

  // The shared constructor must preserve the usual in-place edit by ID,
  // including explicit note changes, while leaving its namesake untouched.
  ctx.Lineup.find=id=>roster.find(id);
  await roster.handle('editRoster',fresh.id);
  assert.equal($('#rosterTitle').value,row.title);
  fields[0].value='调整前排';
  await submit();
  assert.equal(shown,1);
  assert.equal(writes.length,4);
  const edited=writes[3].seasons[db.set].records;
  assert.equal(edited.length,3);
  assert.equal(edited[0].id,fresh.id);
  assert.deepEqual(edited[0].boards,fresh.boards);
  assert.deepEqual(edited[0].notes,{'我的备注':'调整前排'});
  assert.deepEqual(edited.find(r=>r.id===row.id),row);

  // Native save rejects a stale revision. Revert the optimistic row and
  // never disclose the underlying path or issue a second write on retry.
  const pending=clone(draft),other=clone(partial);
  write=()=>{throw '个人阵容文件已在其他位置修改，C:/private/NEVER_SHOW';};
  const failed=roster.savePoster(pending),waiting=roster.savePoster(other);
  const conflict=error=>/已更改/.test(error.message)&&!/NEVER_SHOW|private/.test(error.message);
  await Promise.all([assert.rejects(failed,conflict),assert.rejects(waiting,conflict)]);
  await assert.rejects(roster.savePoster(pending),conflict);
  assert.equal(errors.length,1);
  assert.equal(writes.length,5);
  assert.equal(roster.count,3);
  assert.equal(file.pending,false);
  assert.deepEqual(clone(file.season(db.set).records),edited);
  assert.deepEqual(pending,draft);
  assert.deepEqual(actions,[]);
  assert.equal(ctx.Lineup.custom,target);
  assert.equal(opens,before+1);
}
editor().then(()=>console.log('PASS • 一图流核对与编辑、预览直接另存、同名保护、异步复核与失败回滚'))
  .catch(error=>{console.error(error);process.exitCode=1;});
