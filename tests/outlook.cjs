'use strict';
// Feed exactly the same synthetic planning results into Node and the opt-in
// native rendering check. No client messages, screenshots or player profiles.
const assert=require('node:assert/strict');
const E=require('../ui/engine'),P=require('../ui/playbook'),O=require('../ui/outlook'),T=require('../ui/tempo');
const {turn,db,sample}=require('./rounds.cjs');
const investment={gold:78,level:5,xp:[16,20],augments:['30009'],
  field:[...sample.rounds.early.field,['3563',1]]};
const run=(key,extra={})=>turn(key,{shopComplete:true,...extra});
function story(t,title='',previous){
  const hud=P.hudPlan(db,t,title);
  return P.brief(db,{...t,outlook:O.build(db,t,previous)},{phase:'本地判断',line:t.play.immediate,hud,title});
}

function reconsiderations(){
  const hold=run('pair',{goal:'win'}),view={hud:hold.hud,brief:story(hold)};
  const plan={...hold,outlook:O.build(db,hold)};
  const wait=O.waiting(plan,view);
  assert.deepEqual(wait,{round:'5-2',hp:45,gold:58,level:9,fill:'5557',floor:50,cost:12,cap:50});
  for(const patch of [{manual:true},{brief:{}},{hud:{pace:{kind:'hold'}}},{hud:{pace:{...view.hud.pace,now:true}}}])
    assert.equal(O.waiting(plan,{...view,...patch}),undefined);
  for(const patch of [{shopComplete:false},{streakManual:true},{previewOnly:true}])
    assert.equal(O.waiting({...plan,b:{...plan.b,...patch}},view),undefined);
  const start=(token)=>{
    const m=T.memory();
    m.start('S19-冲第一-目标A','5-2');m.observe(hold);
    const receipt={token:m.expect(wait,12,token),serial:12,round:'5-2',kind:'hold'};
    assert.equal(m.expect(wait,12,token),receipt.token);
    return {m,receipt};
  };
  const progress=(m,key='S19-冲第一-目标A',round='5-3')=>{
    m.start(key,round);
    return m.lastShown();
  };
  const later=patch=>run('pair',{round:'5-3',goal:'win',hp:28,history:[{round:'5-2',hp:45}],...patch});
  const fresh=later(),base=story(fresh);
  for(const token of [undefined,37]){
    const {m,receipt}=start(token);
    if(token)assert.equal(receipt.token,token);
    else assert.ok(Number.isSafeInteger(receipt.token)&&receipt.token>2**52);
    m.displayed(receipt);
    assert.equal(m.expect(wait,12),undefined);
    assert.equal(m.lastShown(),undefined);
    const prior=progress(m),result=story(fresh,'',prior);
    assert.deepEqual(prior,wait);
    assert.match(result.why,/上轮打算升完留 50 金。这轮掉了 17 血.*莫德凯撒.*少 1 金利息/);
    assert.equal(result.why.match(/17 血/g).length,1);
    assert.deepEqual({...result,why:base.why},base);
    const control=T.memory();
    control.start('S19-冲第一-目标A','5-2');control.observe(hold);progress(control);
    assert.deepEqual(m.previous(),control.previous());
    assert.doesNotMatch(JSON.stringify(m.previous()),/floor|cost|token|莫德凯撒|serial|5557/);
    assert.match(story(later({gold:20}),'',prior).why,/上轮打算.*掉了 17 血.*约里克.*刷 3 次/);
    assert.match(story(later({hp:35}),'',prior).why,/上轮打算.*只剩 35 血/);
    assert.match(story(later({hp:45,gold:62}),'',prior).why,/上轮想升完留 50 金.*还差 4 金.*这轮够了/);
    assert.match(story(later({hp:45,xp:[68,76]}),'',prior).why,/升级费从 12 金降到 8 金/);
    for(const change of [{hp:45},{timer:8},{history:[]},{history:[{round:'5-1',hp:45}]},
      {hp:45,gold:62,history:[{round:'5-2',hp:43}]},
      {history:[{round:'5-2',hp:47}]},{hp:28,gold:62},{streakManual:true},{previewOnly:true},
      {shopComplete:false},{bench:[]},{xp:null},{shop:['4569']}]){
      const t=later(change);
      assert.deepEqual(story(t,'',prior),story(t),JSON.stringify(change));
    }
    assert.equal(progress(m,undefined,'5-4'),undefined);
  }
  for(const patch of [{token:0},{serial:11},{round:'5-1'},{kind:'level'},null]){
    const {m,receipt}=start();
    if(patch)m.displayed({...receipt,...patch});
    assert.equal(progress(m),undefined);
  }
  for(const [oldToken,nextToken] of [[37,undefined],[undefined,38],[38,39]]){
    const {m,receipt}=start(oldToken);
    assert.notEqual(m.expect(wait,12,nextToken),receipt.token);
    m.displayed(receipt);
    assert.equal(progress(m),undefined);
  }
  for(const [key,round] of [['S20-冲第一-目标A','5-3'],['S19-冲第一-目标B','5-3'],['S19-保前四-目标A','5-3'],
    [undefined,'5-4'],[undefined,'5-1']]){
    const {m,receipt}=start();
    m.displayed(receipt);
    assert.equal(progress(m,key,round),undefined);
  }
  for(const cancel of [m=>m.forgetDisplay(),m=>m.expect(null,13),m=>m.expect({...wait,gold:59},13)]){
    const {m,receipt}=start();
    m.displayed(receipt);cancel(m);m.displayed(receipt);
    assert.equal(progress(m),undefined);
  }
}

function preview(){
  return [['pair','冲第一',{goal:'win'}],['pair','保前四',{goal:'safe'}],
    ['level','升级补位',{}],['early','投资++',investment],
    ['early','保住过渡羁绊',{}],['pair','低血补前排',{hp:13,gold:12}]].map(([key,label,options])=>{
    const t=run(key,options),{b,play,hud,recruits,review}=t;
    const {fill,compare}=play.tempo;
    const nextFill=fill&&hud?.pace?.fill===fill.id?
      {id:fill.id,level:fill.level,slot:fill.slot+1,star:fill.star,row:fill.row,col:fill.col}:undefined;
    const targets=recruits.map(h=>({id:h.heroId,name:db.heroes.find(c=>c.id===h.heroId).name,
      price:h.price,priority:h.heroId===review?.carry||!!E.core(h)||!!h.merge,recruit:true}));
    const carry=hud?.pace?.pairReserve;
    if(carry&&!targets.some(t=>t.id===carry)){
      const {id,name,price}=db.heroes.find(c=>c.id===carry);
      targets.push({id,name,price,priority:false,recruit:false});
    }
    return {label:b.round+' · '+label,round:b.round,gold:b.economy.gold,season:db.set,
      frame:{...sample.rounds[key],...options,shop:b.shop},augments:b.augments,step:play.immediate,
      rollHold:compare?.chosen==='hold',nextFill,targets,hud,brief:story(t)};
  });
}

if(require.main===module&&process.argv[2]==='--preview')process.stdout.write(JSON.stringify(preview()));
else regressions();

function regressions(){
  reconsiderations();
  const [keep,find,up,invest,transition,lowHealth]=preview();
  assert.match(transition.brief.compare,/佛耶戈换下安妮.*2 主宰、2 法师.*五杀乐队从 3 到 4.*5 人/);
  assert.match(transition.brief.next,/升到 5.*留着安妮.*上佛耶戈/);
  assert.equal(transition.hud.change,null);
  assert.equal(transition.nextFill.id,'3566');
  assert.equal(lowHealth.hud.pace.pairReserve,'4558');
  const start=run('early');
  const units=structuredClone(start.play.move);
  units.tradeoffs.find(t=>t.off==='2550').partial={trait:'K/DA',from:3,to:4,at:5};
  assert.match(O.build(db,{...start,play:{...start.play,move:units}}).compare,/K\/DA从 3 到 4.*5 星/);
  assert.equal(P.deployCell(start.b,start.play,start.hud),undefined);
  assert.equal(start.play.transfer,null);
  assert.ok(!start.play.move.bench.some(p=>p.flag==='上场'));
  const afterLevel=run('early',{level:5,gold:20,xp:[0,20]});
  assert.equal(afterLevel.play.transfer.add,'3566');
  assert.equal(afterLevel.play.transfer.remove,null);
  assert.equal(O.build(db,afterLevel),undefined);
  for(const change of [{bench:[]},{bench:[['4558',1,3]]},{bench:[['3566',null,4]]},
    {field:sample.rounds.early.field.map(([id,n])=>[id==='2550'?'3563':id,n])},
    {field:sample.rounds.early.field.map(([id,n])=>[id,id==='2550'?2:n])},{traits:{主宰:4,法师:4}}]){
    const t=run('early',change);
    assert.doesNotMatch(JSON.stringify(O.build(db,t)||{}),/佛耶戈换下安妮/);
  }
  const bar=story(run('early',{traits:{五杀乐队:6}}));
  assert.doesNotMatch(bar.compare,/五杀乐队从 3 到 4/);
  assert.match(keep.brief.insight,/差 4 金.*留 50 金/);
  assert.match(keep.brief.why,/升 9.*莫德凯撒.*7 五杀乐队.*12 金.*46 金.*少 1 金利息/);
  assert.match(find.brief.compare,/54 金.*升 9.*50 金.*8 金/);
  assert.match(up.brief.compare,/38 金.*少 1 金利息/);
  assert.match(invest.brief.next,/2-5.*升 6.*84 金.*佛耶戈/);
  assert.equal(keep.hud.pace.now,false);
  assert.match(keep.brief.next,/如果先来约里克.*4 金.*合星.*12 血/);
  assert.match(find.brief.why,/两张一星约里克.*2 次.*4 金.*50 金/);
  assert.match(find.brief.next,/约里克.*停.*54 金/);
  assert.match(up.brief.why,/第 4 格.*莫德凯撒.*开 7 五杀乐队.*40 金.*利息不变/);
  assert.match(up.brief.next,/如果升到 9.*空位.*上莫德凯撒/);
  assert.match(invest.brief.why,/投资.*2 金.*80 金.*多 1 次/);
  assert.match(invest.brief.compare,/74 金.*低于 80 金/);
  const stillWaiting=story(run('early',{...investment,xp:[4,20]}));
  assert.match(stillWaiting.next,/还要 16 金.*96 金/);
  assert.doesNotMatch(stillWaiting.next,/84 金/);
  assert.doesNotMatch(story(run('early',{...investment,xp:null})).next,/84 金|升 6/);
  assert.doesNotMatch(story(run('early',{...investment,bench:[]})).next,/佛耶戈|升 6/);
  assert.match(story(run('early',{...investment,gold:82})).why,/2 金可以动用/);
  assert.match(story(run('early',{gold:26,xp:[2,16],streak:-3})).next,/掉了 12 血.*2-5.*佛耶戈/);
  assert.match(story(run('early',{gold:16,xp:[0,28],streak:3})).next,/2-5.*连胜.*佛耶戈/);
  const wounded=story(run('pair',{goal:'win',history:[{round:'5-1',hp:62}]}));
  assert.match(wounded.why,/17 血.*刷 3 次.*48 金/);
  assert.match(wounded.next,/52 金/);
  assert.doesNotMatch(story(run('pair',{goal:'win',history:[{round:'4-7',hp:62}]})).why,/17 血/);
  const hurt=story(run('pair',{gold:12,hp:13}));
  assert.match(hurt.why,/13 血.*刷 3 次.*4 金.*2 金/);
  assert.match(hurt.compare,/少 1 金利息.*约里克/);
  assert.match(hurt.next,/约里克.*停.*6 金/);
  const low=run('pair',{hp:13,gold:4});
  assert.equal(low.timing.hold,true);
  assert.match(story(low).why,/13 血.*约里克.*刚好够买一张/);
  assert.match(story(low).compare,/付费.*2 金.*买不起/);
  assert.match(story(run('pair',{hp:13,gold:1})).why,/买一张还差 3 金/);
  assert.equal(run('pair',{hp:13,gold:6}).timing.keep,4);
  assert.match(story(run('pair',{gold:3})).why,/买一张还差 1 金/);
  assert.doesNotMatch(story(run('pair',{gold:3})).compare,/留.*0 金/);
  assert.match(story(run('pair',{streakManual:true,streak:-3})).why,/补记了 3 连败/);
  const rival={method:'画面推测',inferred:true,units:['4558','4569'],copies:{4558:1,4569:3},observed:'5-2'};
  const seen=patch=>story(run('pair',{rivals:[{...rival,...patch}]})).compare;
  assert.match(seen({}),/侦察时见过约里克/);
  for(const override of [{observed:'4-3'},{observed:'5-5'},{inferred:false},{copies:{}},{method:'侦察推测 · 待核对'}])
    assert.doesNotMatch(seen(override),/侦察|同行/);
  const t=run('pair'),initial=JSON.stringify(t);
  const wait=P.selectPlan(db,run('pair',{gold:62}),'hold','先留钱，不刷新');
  assert.match(story(wait,'先留钱，不刷新').insight,/暂缓升级/);
  const title='最多 D 1 次找约里克 · 56 金停';
  const reduced=P.selectPlan(db,t,'roll',title);
  assert.equal(P.samePace(db,t,title),false);
  assert.equal(P.samePace(db,reduced,title),true);
  assert.equal(P.samePace(db,low,'先留钱，不刷新'),true);
  assert.equal(P.samePace(db,run('early',investment),'先留钱，不刷新'),true);
  assert.equal(P.samePace(db,run('level'),'先留钱，不刷新'),false);
  assert.equal(P.samePace(db,run('level'),'升到 9 级 · 约 8 金'),true);
  assert.equal(P.samePace(db,run('level'),'升到 9 级 · 约 12 金'),false);
  const brief=story(reduced,title);
  assert.match(brief.compare,/56 金.*6 金/);
  assert.match(brief.why,/如果刷 1 次.*见到目标.*预留买牌钱.*52 金/);
  assert.match(brief.next,/56 金/);
  const reducedStory=reason=>P.brief(db,{...reduced,outlook:O.build(db,reduced)},
    {hud:P.hudPlan(db,reduced,title),phase:'AI 已复核',title,line:title,reason});
  for(const reason of ['现在连续刷五次再升九，搜到两星为止。','先花 2 金，到 56 金停手。']){
    const detail=reducedStory(reason);
    assert.equal(detail.why,brief.why);
    assert.equal(detail.next,brief.next);
    assert.doesNotMatch(JSON.stringify(detail),/五次|升九/);
  }
  const observation='前排只差一张，见牌就停。';
  assert.equal(reducedStory(observation).why,observation);
  const buy=run('buy',{hp:28,gold:85,shop:['4558'],bench:[],augments:['30009']});
  const review=reason=>P.brief(db,buy,{phase:'AI 已复核',line:'拿下凯尔 · 4 金',title:'拿下凯尔 · 4 金',
    shopHero:'4558',reason});
  for(const reason of ['买后剩 81 金，仍能守住投资的 80 金。','现在连续刷五次再升九，搜到两星为止。']){
    const detail=review(reason);
    assert.match(detail.why,/本店已有主力/);
    assert.match(detail.compare,/81 金.*80 金/);
    assert.match(detail.next,/确认凯尔/);
    assert.doesNotMatch(detail.why,/五次|升九|81 金|80 金/);
  }
  const explanation='主力已经有合适的装备，刷新会错过这张。';
  assert.equal(review(explanation).why,explanation);
  assert.equal(JSON.stringify(t),initial);
  const original=O.build(db,t);
  for(const patch of [{quest:{}},{swap:{}},{b:{...t.b,opponent:true}},{b:{...t.b,replay:true}},
    {b:{...t.b,economy:{...t.b.economy,levelHeld:true}}},{play:{...t.play,immediate:'本轮先换人'}}]){
    assert.equal(O.build(db,{...t,...patch}),undefined);
  }
  for(const patch of [{manual:true},{missionId:'4569'},{shopHero:'4569'},{title:'先留钱，不刷新'}]){
    const detail=P.brief(db,{...t,outlook:original},{hud:t.hud,line:t.play.immediate,phase:'本地判断',...patch});
    assert.equal(detail.insight,undefined);
  }
  for(const change of [{combat:true},{rolling:true},{draft:true},{choices:['30009']},{round:'6-8'},
    {timer:4},{timer:null},{hp:null},{gold:null},{shopComplete:false},{checkingInvestment:true},
    {shop:['','','4569','','4569']},{traitFocus:'4569'}]){
    assert.equal(O.build(db,run('pair',change)),undefined,JSON.stringify(change));
  }
  for(const change of [{bench:[]},{xp:null},{traits:{五杀乐队:7}},{bench:[['5557',null,4]]}]){
    const result=O.build(db,run('level',change));
    assert.doesNotMatch(JSON.stringify(result||{}),/升 9|第 4 格|7 五杀乐队|38 金/);
  }
  const after=run('level',{level:9,gold:40,xp:[0,80]});
  assert.equal(O.build(db,after),undefined);
  const stopped=run('pair',{gold:54,prior:t.tempo.window});
  assert.equal(O.build(db,stopped),undefined);
  const offer=run('pair',{shop:['','4569'],gold:54,prior:t.tempo.window});
  assert.equal(story(offer).insight,undefined);
  assert.notEqual(story(offer).next,find.brief.next);
  // Optional copy must never place a mark, replace the target, change the budget
  // or revive one of the alternatives when the actual board has changed.
  for(const turn of [t,after,stopped,offer]){
    const withStory={...turn,outlook:original};
    assert.deepEqual(P.boardMarks(db,withStory),P.boardMarks(db,turn));
    assert.deepEqual(P.planChoices(db,withStory),P.planChoices(db,turn));
    assert.deepEqual(P.hudPlan(db,withStory),P.hudPlan(db,turn));
  }
  console.log('PASS • 置顶取舍、补位条件、掉血改判、投资与对子预算，假设不改变操作权限');
}
