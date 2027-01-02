'use strict';
const assert=require('node:assert/strict');
const book=require('../ui/season-book.js');
const rows=[
  {source:'装备',title:'装备 · 甲'},{source:'教练策略',title:'备战'},
  {source:'阵容运营',title:'队伍 · 阵容运营'}, {source:'版本公告',title:'旧更新'}
];
const counts={'装备':56,'弈子':4,'版本公告':88};
assert.deepEqual(book.groups(rows,counts).map(s=>[s.kind,s.count]),[['阵容运营',1],['教练策略',1],['弈子',4],['装备',56]]);
assert.deepEqual(book.groups(rows).map(s=>s.kind),['装备','教练策略','阵容运营']);
assert.equal(book.caption(rows[2]),'队伍');
assert.equal(book.caption(rows[0]),'装备 · 甲');
for(const source of ['装备','强化','羁绊机制','弈子','版本公告','赛季机制','过渡样本','未知']){
  assert.equal(book.canEdit(source),false);
  assert.equal(book.key(source,'1','标题','','19.2d'),'');
}
for(const source of ['教练策略','阵容运营','运营参考'])assert.ok(book.canEdit(source));
const key=(id,v='19.2d')=>book.key('阵容运营',id,'同名阵容','',v);
assert.notEqual(key('1'),key('2'));
assert.notEqual(key('1'),key('1','19.3'));
assert.notEqual(book.key('运营参考','','甲','https://a','19.2d'),book.key('运营参考','','甲','https://b','19.2d'));

{
  const source='DataTFT 攻略',notes={core:'连胜过渡',open:'看前排质量',early:'先做前排装',mid:'留对子',late:'分边站位'};
  const c={kind:'guide',compId:'71',strategyKey:'a'.repeat(64),strategyGuide:notes};
  const db={provider:'datatft',set:19,version:'19.2d',comps:[c]};
  assert.equal(book.guide(db,c),notes);
  const noText={kind:'guide',compId:'72',name:'乙',heroes:[{heroId:'2',isCarry:true,position:'4,3'}]};
  const part={...c,compId:'73',strategyGuide:{core:'已核对'}};
  const conflict={...c,compId:'74',strategyRosterConflict:true};
  const more={...db,comps:[c,noText,part,conflict,{kind:'roster',compId:'roster-4'}, {...c,imported:true}]};
  assert.equal(book.coverageLabel(more),'运营攻略 2 / 4 套，其中 1 套仅有部分段落');
  assert.deepEqual(book.coverage(more,part).missing,['开局条件','前期','中期','后期']);
  assert.equal(book.coverage(more,conflict).conflict,true);
  assert.equal(book.guide(more,conflict),null);
  const blank={...c,strategyGuide:{mid:' '}};
  assert.equal(book.guide({...db,comps:[blank]},blank),null);
  assert.equal(book.coverageLabel({...more,provider:'other'}),'');
  const reply={...noText,strategyGuide:notes,strategyKey:c.strategyKey,strategySync:{detail:12},
    heroes:[{...noText.heroes[0],position:'1,1'}],steps:[{peopleNum:6}]};
  for(const delta of [{name:'甲'},{kind:'roster'},{compId:'73'},{strategyKey:'bad'},{imported:true},{strategyRosterConflict:true},
    {heroes:[{heroId:'2',isCarry:false}]},{heroes:[{heroId:'3',isCarry:true}]},{strategyGuide:{core:' '}}]){
    assert.equal(book.applyGuide(more,noText,{...reply,...delta}),false);
    assert.equal(noText.strategyGuide,undefined);
  }
  assert.equal(book.applyGuide(more,noText,reply),true);
  assert.equal(noText.heroes[0].position,'4,3');
  assert.equal(noText.steps,undefined);
  assert.equal(book.coverageLabel(more),'运营攻略 3 / 4 套，其中 1 套仅有部分段落');
  for(const delta of [{strategySync:{detail:9}},{strategyKey:'c'.repeat(64)},{strategyGuide:{...notes,core:'  '}}]){
    assert.equal(book.applyGuide(more,noText,{...reply,...delta}),false);
    assert.equal(noText.strategyGuide,notes);
  }
  assert.equal(book.guide(db,{...c}),null);
  const unseen={kind:'guide',name:'未加载站位',compId:'75',heroes:[
    {heroId:'1234',isCarry:true},{heroId:'2222',isCarry:false}],steps:[{peopleNum:6}],conditions:[]};
  const diagramDb={...db,comps:[unseen]},steps=unseen.steps;
  const diagram={...structuredClone(unseen),heroes:unseen.heroes.map((h,i)=>({...h,position:i?'1,4':'4,3'})),
    diagram:{lead:'1234',positions:{'1234':23,'2222':3}},augments:['临时增益'],opening:[],
    strategyGuide:notes,strategyKey:'a'.repeat(64),strategySync:{detail:42}};
  for(const bad of [{name:'更名'},{diagram:{lead:'2222'}},{steps:[{peopleNum:7}]},{strategyKey:'invalid'},
    {conditions:[{type:'hex',value:'1'}]},{heroes:diagram.heroes.map(h=>({...h,position:'4,3'}))},
    {heroes:diagram.heroes.map(h=>({...h,isCarry:!h.isCarry}))}]){
    assert.equal(book.applyDiagram(diagramDb,unseen,{...diagram,...bad}),false);
    assert.equal(unseen.heroes[0].position,undefined);
    assert.equal(unseen.strategyGuide,undefined);
  }
  const missing=structuredClone(unseen),without={...diagram};
  delete without.strategyGuide;
  assert.ok(book.applyDiagram({...db,comps:[missing]},missing,without));
  assert.equal(missing.strategyGuide,undefined);
  assert.equal(missing.heroes[0].position,'4,3');
  assert.ok(book.applyDiagram(diagramDb,unseen,diagram));
  assert.equal(unseen.steps,steps);
  assert.equal(unseen.strategyGuide,notes);
  assert.equal(unseen.heroes[0].position,'4,3');
  assert.equal(book.applyDiagram(diagramDb,unseen,diagram),false,'an existing diagram cannot be overwritten by a late manual fetch');
  for(const delta of [{archive:{}},{imported:true},{kind:'roster'},{strategyKey:'stale'}]){
    const other={...c,...delta};
    assert.equal(book.guide({...db,comps:[other]},other),null);
  }
  assert.equal(book.guide({...db,provider:'other'},c),null);
  assert.equal(book.guide({...db,set:20},c),null);
  assert.equal(book.canEdit(source),false);
  assert.equal(book.key(source,'71','甲','','19.2d'),'');
  assert.equal(book.caption({title:'甲 · '+source,source}),'甲');
  assert.deepEqual(book.groups([],{[source]:32}).map(g=>[g.kind,g.items.length,g.count]),[[source,0,32]]);
  const escaped=s=>s.replaceAll('<','&lt;');
  const body='核心思路　连胜过渡\n开局条件　看前排质量\n前期　先做前排装\n中期　留对子\n后期　分边站位';
  assert.deepEqual(book.paragraphs(body),notes);
  const shown=book.guideHTML(notes,escaped,'mid');
  assert.equal(shown,book.guideHTML(book.paragraphs(body),escaped,'mid'));
  assert.equal(shown.match(/<dt>/g).length,5);
  assert.equal(shown.match(/aria-current/g).length,1);
  assert.match(shown,/data-guide-part="mid" aria-current="step"/);
  assert.equal(book.guideHTML({late:' '},escaped),'');
  assert.doesNotMatch(book.guideHTML({early:'<script>坏</script>'},escaped),/<script>|后期/);
  const linked={early:'3-2 稳场',mid:'4-1/4-2 看同行',late:'4-2 补前排'};
  assert.equal(book.guidePhase('3-2',linked),'early');
  assert.equal(book.guidePhase('4-1',linked),'mid');
  assert.equal(book.guidePhase('4-2',linked),'late');
  assert.equal(book.guidePhase('4-1',{mid:'4-1 看装备'}),'late');
  assert.equal(book.guidePhase('4-1',{...linked,mid:'14-1和4-10或1-4-1'}),'late');
  assert.equal(book.guidePhase('4-1',{...linked,early:'4-1',mid:'过渡'}),'late');
  assert.equal(book.mentionsRound('4-1 看同行','4-.*'),false);
  const receipt={id:'71',round:'4-1',version:'19.2d',phase:'中期'};
  const active={...c,strategyGuide:linked},live={...db,comps:[active]};
  assert.equal(book.guideCredit(live,active,'4-1',receipt),'已读 DataTFT 中期攻略');
  for(const change of [{id:'72'},{phase:'后期'},{round:'4-2'},{version:'19.2c'}])
    assert.equal(book.guideCredit(live,active,'4-1',{...receipt,...change}),'');
  assert.equal(book.guideCredit(live,active,'4-1',null),'');
  assert.deepEqual(['1-2','2-7','3-1','4-1','10-7','','2-0','03-2','7-8','11-1'].map(book.guidePhase),
    ['early','early','mid','late','late','','','','','']);
}
require('./guide-review.cjs');
