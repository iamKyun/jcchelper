'use strict';
// A placement belongs to one saved match. Resolve that exact object again on
// submit: an incoming result or a new selection must never edit a different match.
const ReviewRank=(()=>{
  function button(game){
    if(!game)return '';
    const known=Number.isInteger(game.place)&&game.place>=1&&game.place<=8;
    const label=known?'更正名次':'补录名次';
    return (known&&game.placeSource==='manual'?'<em class="rankSource">手动</em>':'')+
      Actions.button('class="rankEdit '+(known?'text':'outline')+'" data-do="reviewRank" aria-haspopup="dialog"',
        known?'edit':'medal',label,null,label);
  }
  function show(){
    const game=Journal.selected();
    if(!game||tab!=='review'||dialog.open)return;
    const known=Number.isInteger(game.place)&&game.place>=1&&game.place<=8;
    const current=known?game.place:null;
    const last=game.turns.at(-1),title=known?'更正名次':'补录名次';
    const choices=Array.from({length:8},(_,i)=>i+1).map(n=>
      '<label><input type="radio" name="rank" value="'+n+'"'+(n===current?' checked':'')+'>'+
      '<span>'+n+' <small>名</small></span></label>').join('');
    showModal('<div class="popupTitle"><h2>'+icon('medal')+title+'</h2>'+action('close','close','关闭')+'</div>'+
      '<form id="reviewRankForm"><p class="rankGame">'+esc(last.team)+'</p><p class="rankDate">'+
      esc(new Date(game.date).toLocaleString('zh-CN'))+' · 最后记录 '+esc(last.round)+'</p>'+
      '<fieldset><legend>这局最终排第几？</legend><div class="rankGrid">'+choices+'</div>'+
      (known?'<label class="rankUnknown"><input type="radio" name="rank" value="unknown">名次未知</label>':'')+
      '</fieldset><p class="rankNote">仅修改本机这条复盘。前四率只统计名次已知的对局。</p>'+
      '<div class="rankFooter">'+Actions.button('type="button" class="outline" data-do="close"','close','取消修改',null,'取消')+
      Actions.button('class="primary" type="submit" disabled','save','保存名次',null,'保存名次')+'</div></form>');
    const form=$('#reviewRankForm'),save=form.querySelector('button[type="submit"]');
    const chosen=()=>{
      const v=form.elements.namedItem('rank').value;
      if(v==='unknown'&&known)return null;
      return /^[1-8]$/.test(v)?Number(v):undefined;
    };
    form.onchange=()=>{const value=chosen();save.disabled=value===undefined||value===current;};
    form.onsubmit=event=>{
      event.preventDefault();
      const value=chosen();
      if(value===undefined||value===current||!dialog.open||!form.isConnected)return;
      const updated=tab==='review'&&Journal.setPlace(game,value);
      closeModal();
      if(!updated)toast('复盘已更新，请核对这局的名次');
      $('#review .rankEdit')?.focus({preventScroll:true});
    };
    form.querySelector('input:checked')?.focus({preventScroll:true});
  }
  return {button,show};
})();
