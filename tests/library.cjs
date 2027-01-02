'use strict';
const assert=require('node:assert/strict');
const {matches,merge}=require('../ui/library');
const same={name:'同名阵容',heroes:[{heroId:'h',heroName:'测试英雄'}],traits:[{name:'护卫'}]};
const ranked=[
  {c:{...same,compId:'high',sampleCount:65,gameCode:'code'}},
  {c:{...same,compId:'low',sampleCount:11,gameCode:''}}
];
const saved=['mine-pinned','mine-star','mine-new'].map((compId,i)=>({
  ...same,compId,gameCode:'',sampleCount:0,archive:{pinned:i===0,favorite:i===1,notes:{'我的备注':'留蓝 BUFF'}}
}));
const before=JSON.stringify([ranked,saved]);
const ids=(filter,sort='fit')=>merge(ranked,saved,filter,sort).map(r=>r.c.compId);
const mine=saved.map(c=>c.compId);
assert.deepEqual(ids('all'),[...mine,'high','low']);
assert.deepEqual(ids('mine'),mine);
assert.deepEqual(ids('recommended'),['high','low']);
assert.deepEqual(ids('code'),['high']);
assert.deepEqual(ids('other'),[...mine,'low']);
assert.deepEqual(ids('large'),['high']);
for(const sort of ['pick','sample','avg','top4','win']){
  assert.deepEqual(ids('all',sort),['mine-pinned','high','low','mine-star','mine-new']);
  assert.deepEqual(ids('other',sort),['mine-pinned','low','mine-star','mine-new']);
}
assert.equal(merge([],saved,'all','fit').length,3);
assert.equal(merge(ranked,[],'all','fit').length,2);
const heroes={h:{aliases:['别称']}},short=()=> '简称';
const search=q=>merge(ranked,saved,'all','fit').filter(({c})=>matches(c,q,heroes,short));
for(const q of ['同名','护卫','测试英雄','简称','别称'])assert.equal(search(q).length,5);
assert.deepEqual(search('蓝 buff').map(r=>r.c.compId),mine);
assert.equal(search('未找到').length,0);
assert.equal(matches(same,'kda阿卡丽',{h:{formLabels:['KDA阿卡丽']}},short),true);
assert.equal(matches(same,'kda阿卡丽',{h:{formLabels:['真实伤害阿卡丽']}},short),false);
assert.equal(matches(saved[0],'额外名称',heroes,short,'额外名称'),true);
const E=require('../ui/engine'),db={hex:{31:'专属强化'}};
const localRow=merge(ranked,saved,'all','fit')[0];
assert.equal(localRow.required,undefined);
assert.deepEqual(E.missingConditions(db,localRow.c,{}),[]);
const guide={...ranked[0].c,conditions:[{type:'hex',value:'31'}]};
const row=merge([{c:guide,required:E.missingConditions(db,guide,{})}],saved,'code','fit')[0];
assert.equal(row.required.length,1);
assert.equal(E.missingConditions(db,row.c,{choices:['31']}).length,1);
assert.equal(E.missingConditions(db,row.c,{augments:['31']}).length,0);
assert.equal(JSON.stringify([ranked,saved]),before);
console.log('PASS • 同一阵容库的推荐与自定义、同名分离、筛选、置顶、统计排序、别称与本机备注');
