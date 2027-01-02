'use strict';

// The search index mixes factual records with playbooks. Only actionable
// strategies have a personal editor. New data types are read-only by default.
const SeasonBook=(()=>{
  const guideSource='DataTFT 攻略';
  const fields=[['core','核心思路'],['open','开局条件'],['early','前期'],['mid','中期'],['late','后期']];
  const sections=[
    [guideSource,guideSource,'套'],
    ['阵容运营','阵容运营','套','routeList'],['教练策略','教练策略','条','strategyList'],
    ['弈子','弈子与解锁','名'],['羁绊机制','羁绊','种'],['装备','装备','件'],['强化','强化符文','个'],
    ['赛季机制','赛季机制','条'],['条件补充','条件补充','条'],
    ['DataTFT','阵容与统计','套'],['过渡样本','过渡样本','组'],['本地推算','过渡与留牌','条'],
    ['社区攻略','社区攻略','条'],['运营参考','运营参考','条']
  ];
  const byKind=new Map(sections.map(row=>[row[0],row]));
  const canEdit=source=>['阵容运营','教练策略','运营参考','社区攻略','本地推算'].includes(source);
  const caption=k=>{
    const suffix=' · '+k.source;
    return k.title.endsWith(suffix)?k.title.slice(0,-suffix.length):k.title;
  };
  function groups(rows,counts=null){
    const buckets=new Map();
    for(const row of rows){
      if(!byKind.has(row.source))continue;
      if(!buckets.has(row.source))buckets.set(row.source,[]);
      buckets.get(row.source).push(row);
    }
    // Keep the first (most relevant) search hit at the top.
    const order=counts?sections:Array.from(buckets.keys(),k=>byKind.get(k));
    return order.map(([kind,name,unit,style=''])=>{
      const items=buckets.get(kind)||[];
      return {kind,name,unit,style,items,count:counts?.[kind]??items.length};
    }).filter(s=>s.count>0);
  }
  function key(source,id,title,url,version){
    if(!canEdit(source))return '';
    if(source==='运营参考'&&url)return JSON.stringify([source,url,id]);
    return JSON.stringify([source,version,id,title]);
  }
  // The library owns identity and version. An imported or saved copy may
  // have the same title or even carry extra fields copied from a guide.
  function guide(db,c){
    if(db?.provider!=='datatft'||!String(db.version).startsWith(db.set+'.')||
       c?.kind!=='guide'||c.archive||c.imported||!db.comps?.includes(c)||
       !/^[0-9a-f]{64}$/.test(c.strategyKey||''))return null;
    return c.strategyGuide||null;
  }
  function paragraphs(body){
    const notes={};
    for(const line of String(body||'').split('\n')){
      const field=fields.find(([,label])=>line.startsWith(label+'　'));
      if(field)notes[field[0]]=line.slice(field[1].length+1);
    }
    return notes;
  }
  function guidePhase(round){
    if(!/^(?:10|[1-9])-[1-7]$/.test(round||''))return '';
    const n=Number(round.split('-')[0]);
    return n<=2?'early':n===3?'mid':'late';
  }
  function guideHTML(notes,escape,phase=''){
    if(!notes)return '';
    const rows=fields.flatMap(([key,label])=>{
      const text=typeof notes[key]==='string'?notes[key].trim():'';
      if(!text)return [];
      const stage=key==='early'||key==='mid'||key==='late';
      const current=stage&&key===phase?' aria-current="step"':'';
      return ['<div class="'+(stage?'guidePhase':'guidePoint')+'" data-guide-part="'+key+'"'+current+'><dt>'+label+
        '</dt><dd>'+escape(text)+'</dd></div>'];
    });
    return rows.length?'<dl class="guideNotes">'+rows.join('')+'</dl>':'';
  }
  return {groups,canEdit,caption,key,guideSource,guide,paragraphs,guidePhase,guideHTML};
})();
if(typeof module!=='undefined')module.exports=SeasonBook;
