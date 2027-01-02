'use strict';
// Exercise the actual frame dispatch and local journal with synthetic games.
// No WebView, user storage, live client, wall clock or matchmaking is involved.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const vm=require('node:vm');
const source=file=>fs.readFileSync(require.resolve('../ui/'+file+'.js'),'utf8');
const app=source('app');
const dispatch=app.slice(app.indexOf('let settlementBoard='),app.indexOf('LibrarySync.init();'));
assert.ok(dispatch.includes('function frame(data)')&&dispatch.includes('function receive(msg)'));
const match={compId:'77',name:'实战阵容',heroes:[],top4Rate:51};
const initial=1700000000000;
function create(history=[]){
  let now=initial,writes=0;
  const data=new Map([['buddyRounds2',JSON.stringify(history)]]);
  const pane={scrollTop:27,contains:()=>false},record={checked:true},picker={focus(){}};
  const control={setAttribute(){},focus(){},scrollIntoView(){}};
  const dialog={open:false},radio={value:''},save={disabled:true},messages=[];
  const form={isConnected:false,elements:{namedItem:()=>radio},
    querySelector:s=>s==='button[type="submit"]'?save:null};
  const noop=()=>{},bypass={receive:()=>false};
  const env={
    Date:class extends Date {static now(){return now;}},
    E:require('../ui/engine'),DecisionReview:require('../ui/decision'),
    db:{set:19,version:'19.2d',comps:[match],hex:{}},heroes:{},live:true,tab:'review',
    native:null,source:'live',state:null,auto:{},signal:'',res:'',mismatch:0,importing:false,
    pasteTab:null,poster:false,lastBoard:'',TargetScan:{cancel:noop,observe:noop},
    Studio:bypass,Poster:bypass,Coach:{...bypass,advance:noop,overlay:noop,scouted:noop,
      hasSession:()=>false,newGame:f=>f.round==='1-2'},
    Lineup:{find:()=>match},Mains:{stamp:()=>1},Guide:{preview:noop},Notebook:{invalidate:noop},
    Motion:{enter:noop,recognition:noop},Sounds:{stopSalute:noop},
    localStorage:{getItem:k=>data.get(k),setItem:(k,v)=>{data.set(k,v);if(k==='buddyRounds2')writes++;}},
    $:k=>({'#review':pane,'#recordGames':record,'#reviewSelect':picker,'#reviewRankForm':form}[k]||control),
    document:{activeElement:null},getComputedStyle:()=>({position:'sticky'}),
    Actions:{button:(attrs,glyph,label)=>label,selectLabel:''},short:x=>x,esc:x=>String(x??''),action:()=>'',icon:()=>'',
    dialog,showModal:html=>{dialog.html=html;dialog.open=true;form.isConnected=true;},
    closeModal:()=>{dialog.open=false;form.isConnected=false;},toast:text=>messages.push(text),
    empty:()=>({}),boardNow:()=>({}),setStatus:noop,
    clearBoard(){env.source='';env.state=null;env.auto={};},render(){env.journal.paint();}
  };
  vm.runInNewContext(source('journal')+'\n'+source('review-rank')+'\n'+dispatch+
    '\nthis.journal=Journal;this.reviewRank=ReviewRank;this.receive=receive;',env);
  const j=env.journal;
  j.library(env.db);
  const send=(frame,extra={})=>env.receive({type:'frame',data:{source:'live',frame,...extra}});
  function board(round){
    const b={round,match:true,events:[],economy:{gold:52,hp:30,level:8},units:[],traits:{},lock:'77',augments:[]};
    send(b);
    j.observe({b,r:{c:match,matched:[]},play:{gear:{assigned:[]},immediate:'先留钱'},route:{target:8}});
    j.paint();
  }
  const result=(place,settlementId=45,extra={})=>send({finished:true,place,settlementId,...extra});
  const choose=value=>{radio.value=value;form.onchange();};
  const submit=()=>form.onsubmit({preventDefault:noop});
  return {j,pane,record,env,send,board,picker,result,dialog,messages,save,choose,submit,rows:()=>JSON.parse(data.get('buddyRounds2')),
    writes:()=>writes,advance:ms=>{now+=ms;},play(){board('5-1');board('5-2');}};
}

{
  const h=create();h.play();
  assert.equal(h.j.selected(),null);
  h.send({match:false}); // An ordinary menu animation before the result.
  h.result(null);
  assert.equal(h.rows()[0].place,null);
  const stale=h.j.selected();
  h.j.select(1);
  h.result(1); // Same observation time cannot prove a later frame.
  assert.equal(h.rows()[0].place,null);
  h.advance(900);h.result(1);
  assert.deepEqual(h.rows().map(g=>g.place),[1]);
  assert.equal(h.rows()[0].turns.length,2);
  assert.equal(h.j.memories(0)[0].places[0],1);
  assert.match(h.pane.innerHTML,/100% 前四 · 1 局有名次/);
  assert.match(h.pane.innerHTML,/reviewTurnTitle"><span>5-1/);
  assert.match(h.pane.innerHTML,/第 1 名/);
  assert.equal(h.pane.scrollTop,27);
  assert.equal(h.j.setPlace(stale,8),false);
  h.advance(50);h.result(7);h.result(null);
  assert.equal(h.writes(),2);
  assert.doesNotMatch(JSON.stringify(h.rows()),/settlementId|pendingPlace/);
}
{
  const h=create();h.board('5-7');h.result(null);
  assert.equal(h.writes(),0);
  h.advance(1000);h.result(2);
  assert.deepEqual(h.rows().map(g=>g.place),[2]);
  assert.equal(h.writes(),1);
}
{
  const h=create();h.play();h.result(3);h.advance(90);h.result(1);
  assert.equal(h.writes(),1);assert.equal(h.rows()[0].place,3);
  const loaded=create(h.rows());loaded.result(1);
  assert.equal(loaded.writes(),0);
}
{
  const h=create();h.play();h.result(null);
  const loaded=create(h.rows());loaded.advance(900);loaded.result(1);
  assert.equal(loaded.writes(),0);
  assert.equal(loaded.rows()[0].place,null);
}
// A direct result with a rank must be linked as strictly as a delayed one.
for(const before of [
  h=>{h.send({match:false});h.advance(40001);},
  h=>{h.advance(39000);h.send({match:false});h.advance(2000);},
  h=>{h.advance(41000);h.send({match:true,traits:{},round:'5-9'});},
  h=>{h.advance(41000);h.send({match:true,traits:{},round:null});},
  h=>h.advance(-10),
  h=>{h.env.receive({type:'suspended'});h.advance(7000);},
  h=>{h.env.receive({type:'suspended'});h.send({match:false});},
  h=>{h.env.receive({type:'suspended'});h.advance(180000);h.board('3-3');h.board('3-4');},
  h=>{h.env.receive({type:'suspended'});h.advance(3000);h.board('5-1');},
  h=>h.env.receive({type:'error',data:'暂时没有画面'}),
  h=>{for(const data of [false,true])h.env.receive({type:'live',data});},
  h=>h.send({match:true,round:'5-3',traits:{}},{held:true}),
  h=>h.send({match:true,round:'5-3',roundHeld:true,traits:{}}),
  h=>h.send({match:true,round:'5-3',fromPaste:true,traits:{}}),
  h=>h.send({match:true,round:'5-3',traits:{}},{scanRequest:7}),
  h=>h.send({scout:true}),
  h=>h.send({draft:true}),
  h=>{h.env.db.set=20;h.j.library(h.env.db);},
  h=>{h.env.db.version='19.3';h.j.library(h.env.db);}
]){
  const h=create();h.play();before(h);h.result(1,63);
  assert.deepEqual(h.rows().map(g=>g.place),[null],String(before));
  assert.match(h.pane.innerHTML,/名次未知/);
  h.advance(500);h.result(1,63);h.result(1,64);
  assert.equal(h.writes(),1);
  assert.ok(h.j.setPlace(h.j.selected(),5),'manual result still available');
  h.result(1,65);
  assert.deepEqual(h.rows().map(g=>g.place),[5]);
  assert.equal(h.rows()[0].placeSource,'manual');
}
for(const invalid of [null,0,-1,1.5,'17',Number.MAX_SAFE_INTEGER+1]){
  const h=create();h.play();h.result(1,invalid);
  assert.deepEqual(h.rows().map(g=>g.place),[null]);
}
for(const extra of [{match:true},{combat:true},{round:'6-3'},{choices:['77']}]){
  const h=create();h.play();h.result(1,71,extra);
  assert.equal(h.writes(),0,'board/round signals do not prove a final rank');
  h.board('5-3');h.result(3,72);
  assert.deepEqual(h.rows().map(g=>g.place),[3]);
}
{
  const h=create();h.play();h.send({match:false});h.advance(40000);
  h.result(1,12);
  assert.deepEqual(h.rows().map(g=>g.place),[1]);
}
for(const late of [false,true]){
  const h=create();h.play();h.env.receive({type:'suspended'});h.advance(3000);
  // A fresh own combat observation is evidence even if it is not journalled.
  h.send({match:true,round:'5-2',combat:true,traits:{}});
  h.advance(1200);h.send({match:false});
  if(late){h.result(null,78);h.advance(1900);}
  h.result(1,78);
  assert.deepEqual(h.rows().map(g=>g.place),[1]);
  assert.equal(h.rows()[0].turns.length,2);
}
{
  const h=create();h.play();h.env.receive({type:'suspended'});h.advance(2500);
  h.board('3-2'); // One misread must not move the last reliable round back.
  h.send({match:true,round:'5-3',combat:true,traits:{}});
  h.advance(500);h.result(2,82);
  assert.deepEqual(h.rows().map(g=>g.place),[2]);
}
{
  const h=create();h.play();h.env.receive({type:'suspended'});h.advance(140000);
  h.board('1-2');h.board('1-3');h.result(7,85);
  assert.deepEqual(h.rows().map(g=>g.place),[7,null]);
}
{
  const h=create();h.play();h.result(3,88);
  h.advance(1000);h.board('1-2');h.board('1-3');
  h.result(1,88);h.result(1,87);
  assert.ok(h.j.active(),'late results from the previous game must not finish the new one');
  assert.equal(h.writes(),1);
  h.result(2,89);
  assert.deepEqual(h.rows().map(g=>g.place),[2,3]);
}
{
  const h=create();h.play();h.result(null,78);h.advance(150);
  h.result(1,77); // An older delivery cannot invalidate the current pending one.
  h.advance(300);h.result(4,78);
  assert.deepEqual(h.rows().map(g=>g.place),[4]);
}
{
  const h=create();h.play();h.result(null,80);h.advance(150);
  h.env.Lineup.custom=match;
  h.result(2,80);
  assert.deepEqual(h.rows().map(g=>g.place),[2]);
  assert.equal(h.env.Lineup.custom,match);
}
for(const before of [
  h=>{h.send({match:false});h.advance(41000);},
  h=>h.env.receive({type:'suspended'}),
  h=>{for(const data of [false,true])h.env.receive({type:'live',data});}
]){
  const h=create();h.play();before(h);h.result(null);h.advance(1200);h.result(1);
  assert.deepEqual(h.rows().map(g=>g.place),[null],String(before));
}
for(const interrupt of [
  h=>h.env.receive({type:'suspended'}),
  h=>h.env.receive({type:'error',data:'等待金铲铲 PC 版启动'}),
  h=>{for(const data of [false,true])h.env.receive({type:'live',data});},
  h=>h.send({match:false}),
  h=>h.send({match:true,round:'1-2',traits:{}}),
  h=>h.send({replay:true,finished:true,place:1,settlementId:45}),
  h=>h.send({finished:true,place:1,settlementId:45},{source:'clipboard'}),
  h=>h.send({finished:true,place:1,settlementId:45},{held:true}),
  h=>h.result(1,45,{seasonMismatch:18}),
  h=>h.result(1,45,{fromPaste:true}),
  h=>h.result(1,45,{scout:true}),
  h=>h.result(1,46),
  h=>h.result(1,null),
  h=>h.advance(13000),
  h=>{h.advance(9000);h.result(null);h.advance(4000);},
  h=>h.advance(-2000),
  h=>{h.env.db.set=20;h.j.library(h.env.db);},
  h=>{h.env.db.version='19.3';h.j.library(h.env.db);},
  h=>h.j.finish(),
  h=>h.j.discard(),
  h=>{h.record.checked=false;h.result(1);h.record.checked=true;}
]){
  const h=create();h.play();h.result(null);h.advance(100);interrupt(h);h.advance(50);h.result(1);
  assert.deepEqual(h.rows().map(g=>g.place),[null],String(interrupt));
  assert.equal(h.writes(),1);
}
for(const id of [null,0,-1,1.2,'45',Number.MAX_SAFE_INTEGER+1]){
  const h=create();h.play();h.result(null,id);h.advance(100);h.result(1,id);
  assert.equal(h.rows()[0].place,null);
}
{
  const h=create();h.play();h.result(null);h.j.clear();h.advance(30);h.result(1);
  assert.deepEqual(h.rows(),[]);
}
{
  const h=create();h.play();h.result(null);
  const game=h.j.selected();
  for(const invalid of [undefined,0,9,1.1,'2',true,NaN]){
    assert.equal(h.j.setPlace(game,invalid),false);
    h.advance(1);h.result(invalid);
  }
  assert.equal(h.j.setPlace({...game},2),false);
  assert.equal(h.j.setPlace(game,7),true);
  assert.equal(h.j.setPlace(game,3),false);
  assert.match(h.pane.innerHTML,/0% 前四 · 1 局有名次/);
  assert.equal(h.j.setPlace(h.j.selected(),null),true);
  h.advance(200);h.result(1);
  assert.equal(h.rows()[0].place,null);
  assert.equal(h.rows()[0].placeSource,'manual');
  assert.match(h.pane.innerHTML,/暂无名次/);
}
{
  const h=create();h.play();h.result(null);
  const old=h.rows()[0];old.turns.at(-1).team='旧阵容';
  const both=create([old]);both.play();both.result(null);
  assert.equal(both.rows()[0].date,both.rows()[1].date);
  both.picker.onchange({target:{value:'1'}});
  const picked=both.j.selected();
  assert.equal(picked.turns.at(-1).team,'旧阵容');
  both.advance(900);both.result(1);
  assert.equal(both.j.selected(),picked);
  assert.deepEqual(both.rows().map(g=>g.place),[1,null]);
  assert.equal(both.j.setPlace(picked,8),true);
  assert.deepEqual(both.rows().map(g=>g.place),[1,8]);
  assert.match(both.pane.innerHTML,/50% 前四 · 2 局有名次/);
}
{
  const h=create();h.play();h.env.reviewRank.show();
  assert.equal(h.dialog.open,false);
  h.result(null);
  assert.match(h.pane.innerHTML,/补录名次/);
  h.env.reviewRank.show();h.choose('2');
  assert.equal(h.save.disabled,false);
  h.advance(350);h.result(1);h.submit();
  assert.equal(h.dialog.open,false);
  assert.match(h.messages.at(-1),/复盘已更新/);
  assert.deepEqual(h.rows().map(g=>g.place),[1]);
  assert.match(h.pane.innerHTML,/更正名次/);
  h.env.reviewRank.show();
  h.choose('1');assert.equal(h.save.disabled,true);
  h.choose('7');h.submit();
  assert.equal(h.rows()[0].place,7);
  assert.match(h.pane.innerHTML,/手动/);
  h.env.reviewRank.show();h.choose('unknown');h.submit();
  assert.equal(h.rows()[0].place,null);
  h.advance(600);h.result(2);
  assert.equal(h.rows()[0].place,null);
}

{
  const sample=require('./rounds.cjs');
  const opportunity=require('../ui/decision').candidate(sample.turn('pair',{shopComplete:true}),sample.db);
  const local=create();local.play();local.result(null);
  const a=local.j.selected(),before=local.j.memories(0);
  assert.equal(local.j.feedback(a,'sight'),false);
  a.decision=opportunity;
  local.j.paint(true);
  assert.match(local.pane.innerHTML,/保前四还是冲第一/);
  assert.match(local.pane.innerHTML,/54 金停/);
  assert.match(local.pane.innerHTML,/升 9 留 50 金还差 4 金/);
  assert.match(local.pane.innerHTML,/标记问题/);
  assert.equal(local.j.feedback(a,'not-a-category'),false);
  assert.equal(local.j.feedback({...a},'late'),false);
  assert.ok(local.j.feedback(a,'sight'));
  assert.equal(local.rows()[0].feedback,'sight');
  assert.ok(local.j.feedback(a,'budget'));
  assert.equal(local.rows()[0].feedback,'budget');
  assert.ok(local.j.feedback(a,'budget'));
  assert.ok(!('feedback' in local.rows()[0]));
  assert.ok(local.j.feedback(a,'late'));
  assert.deepEqual(local.j.memories(0),before,'annotations never alter advice or preferences');
  local.advance(350);local.result(1);
  assert.equal(local.rows()[0].feedback,'late');
  assert.equal(local.rows()[0].place,1,'annotation does not block valid delayed results');
  assert.ok(!local.j.feedback(a,'choice'),'stale selection cannot change an updated record');
  const reopened=create(local.rows());
  reopened.j.paint(true);
  assert.equal(reopened.j.selected().feedback,'late');
  assert.ok(reopened.j.feedback(reopened.j.selected(),'choice'));
  assert.ok(reopened.j.setPlace(reopened.j.selected(),3));
  assert.equal(reopened.rows()[0].feedback,'choice');
  reopened.j.clear();
  assert.equal(reopened.rows().length,0);
}
console.log('PASS • 同场结算晚到、单回合、手工更正、前四率、跨局隔离与相同时间戳');
