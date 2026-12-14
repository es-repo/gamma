'use strict';
const $=id=>document.getElementById(id);
const state={muted:localStorage.getItem('mute')==='yes'};
const esc=v=>String(v??'').replace(/[&<>"']/g,c=>'&#'+c.charCodeAt(0)+';');
const fmt=sec=>[Math.floor(sec/60),sec%60].map(x=>String(x).padStart(2,'0')).join(':');
const score=(r,b)=>'<b class="r">'+r+'</b> : <b class="b">'+b+'</b>';
const label=(b,r)=>r>b.setup.rounds?'Экстра':'Раунд '+r;
const verdict=(b,d)=>d?({red:b.setup.names[0],blue:b.setup.names[1],draw:'Ничья',nc:'Бой не состоялся'}[d.winner]+(d.winner==='nc'?'':' · '+methodLabel(d.method))):'';
let live,lastDraw='',busy=false,online=false,polling=false,generation=0;
function modal(title,html){
 $('caption').textContent=title;$('body').innerHTML=html;
 if(!$('modal').open)$('modal').showModal()
}
function form(title,fields,submit,fn){
 const initial={bout:live.bout.id,rev:live.bout.rev};
 modal(title,'<form>'+fields+'<button class="accent">'+submit+'</button></form>');
 const el=$('body').querySelector('form');
 el.onsubmit=async e=>{
  e.preventDefault();
  const values=Object.fromEntries(new FormData(el));
  const payload=fn(values);
  if(payload && await command(payload,initial))$('modal').close();
 };
 return el
}
async function command(payload,expected){
 if(busy||!online)return false;
 const b=live.bout;
 busy=true;generation++;polling=false;
 try{
 const res=await fetch('/command',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({...payload,...(expected||{bout:b.id,rev:b.rev})})});
 if(!res.ok){alert(await res.text());return false}
 if(payload.action==='wipe'||payload.action==='tournament')return await res.json();
 return true
 }catch{alert('Нет подтверждения. Проверьте табло перед повтором.');return false}
 finally{busy=false;await poll()}
}
function render(d){
 const b=d.bout,s=b.setup,prev=live?.bout,sec=Math.ceil(b.ms/1000),done=!!b.result;
 if(prev?.running&&prev.id===b.id&&b.round===prev.round&&prev.resting===b.resting){
  if(prev.ms>10000&&sec<=10&&sec>0)playSoundEvent(b.resting?'whistle10':'knock10');
  if(prev.ms>0&&!sec&&!done)playSoundEvent(b.resting?'start':'horn0')
 }
 live=d;
 $('alert').hidden=!d.error&&!b.recovery;
 $('alert').textContent=d.error?'Не удалось сохранить данные. Проверьте диск.':b.recovery?'Таймер восстановлен на паузе. Сверьте показания и нажмите «Время».':'';
 $('clock').textContent=fmt(sec);
 updateClock(b);
 $('connected').textContent=d.seats.filter(x=>x.online).length+'/3';
 d.seats.forEach((x,i)=>{
  $('j'+i).innerHTML='<span class="'+(x.online?'ok':'')+'">'+(x.online?'●':'○')+'</span> Судья '+(i+1);
  $('j'+i).title=x.online?'На связи · '+(x.rtt??'—')+' мс':x.paired?'Нет связи':'Не подключён'
 });
 const key=b.id+'/'+b.rev+'/'+b.recovery;
 if(key===lastDraw)return;
 lastDraw=key;
 const ready=s.names.every(x=>x.trim()),rows=b.cards.slice(0,s.rounds+Number(b.extra)),complete=rows[b.round-1].every(Boolean);
 $('event').textContent=[s.event,s.arena].filter(Boolean).join('   /   ').toUpperCase();
 $('heading').textContent=['Бой № '+s.number,s.category,s.rounds+' × '+fmt(s.seconds)].filter(Boolean).join(' · ');
 $('format').textContent=s.rounds+' × '+fmt(s.seconds);
 $('flip').disabled=b.running||done||b.recovery;
 document.querySelectorAll('[data-preset]').forEach((btn,i)=>{
   btn.disabled=b.started;
   btn.setAttribute('aria-pressed',s.seconds===presets[i][2]&&s.rounds===presets[i][1])
 });
 $('phase').textContent=(b.resting?'Перерыв · ':'')+label(b,b.round)+' / '+rows.length;
 $('play').textContent=b.running?'Ⅱ Пауза':'▶ Старт';
 $('play').classList.toggle('pause',b.running);
 $('rest').textContent='Перерыв '+fmt(s.rest);
 $('visibility').textContent=b.public?'Скрыть оценки на арене':'Показать оценки на арене';
 $('visibility').classList.toggle('published',b.public);
 $('received').textContent=label(b,b.round)+' · '+rows[b.round-1].filter(Boolean).length+' / 3';
 $('hint').textContent=done?'Результат сохранён':!ready?'Сначала настройте бой':b.open?'Приём оценок открыт':'Пульты ожидают открытия оценок';
 $('setup').disabled=b.started;
 $('new').disabled=!done;
 $('play').disabled=!ready||done||b.recovery||(!b.running&&(!b.ms||b.open&&!b.resting));
 for(const id of ['clockEdit','reset'])$(id).disabled=!ready||done||b.running;
 $('score').disabled=!ready||done||b.open||b.running||b.recovery;
 $('rest').disabled=!ready||done||b.resting||b.running||b.recovery||b.round>=s.rounds;
 $('next').disabled=done||b.running||!complete||b.round>=s.rounds||b.recovery;
 $('extra').disabled=done||b.running||b.extra||d.decision?.winner!=='draw'||b.recovery;
 $('visibility').disabled=!ready||done||b.recovery;
 $('decision').disabled=!d.decision||done||b.running||b.recovery;
 $('stop').disabled=!ready||done||b.recovery;
 document.querySelectorAll('[data-side]').forEach(btn=>btn.disabled=$('stop').disabled);
 const votes=[0,0];
 for(const [a,z] of d.totals)if(a!==z)votes[Number(z>a)]++;
 const even=rows.some(row=>row.every(Boolean))&&rows.every(row=>row.every(Boolean)||row.every(x=>!x));
 const lead=votes[0]>=2?'Впереди красный':votes[1]>=2?'Впереди синий':'Ничья';
 $('result').textContent=done?verdict(b,b.result):d.decision?'Предварительно · '+verdict(b,d.decision):even?lead+' · '+votes.join(' : '):'';
 $('review').hidden=!done;
 if(done&&prev?.id===b.id&&!prev.result&&$('presenter').hidden){
   if($('modal').open)$('modal').addEventListener('close',showResult,{once:true});
   else showResult()
 }
 for(let i=0;i<2;i++){
 fitName($('name'+i),s.names[i]||'Участник '+(i+1));
 $('club'+i).textContent=s.clubs[i]||(!b.started?'Клуб / страна':'');
 $('sum'+i).innerHTML=d.totals.map((t,j)=>'<div><small>Судья '+(j+1)+'</small><b>'+(rows.some(row=>row[j])?t[i]:'—')+'</b></div>').join('');
 $('pen'+i).textContent='Поправка · '+(b.adjustments[i]>0?'+':'')+b.adjustments[i]
 }
 document.querySelectorAll('[data-pen]').forEach(el=>el.disabled=!ready||done||b.recovery);
 const shortcuts=['10:9','9:10','10:8','8:10','10:7','7:10','10:10'];
 const quick=(c,j,r)=>!done&&!b.recovery&&r+1===b.round&&b.open&&!c?'<div class="fast">'+shortcuts.map((val,k)=>'<button data-r="'+(r+1)+'" data-j="'+(j+1)+'" data-value="'+val+'" title="Судья '+(j+1)+' · '+val+'">'+val+'</button>').join('')+'</div>':'';
 $('rows').innerHTML=rows.map((row,r)=>'<tr class="'+(r+1===b.round?'active':'')+'"><th>'+label(b,r+1)+'</th>'+row.map((c,j)=>'<td><button data-r="'+(r+1)+'" data-j="'+(j+1)+'" '+(done||b.recovery||r+1>b.round||r+1===b.round&&!b.open?'disabled':'')+'>'+(c?score(c.red,c.blue):'—')+'</button>'+quick(c,j,r)+'</td>').join('')+'</tr>').join('');
 $('totals').innerHTML='<tr><th>Итого</th>'+d.totals.map((t,i)=>'<td>'+(rows.some(r=>r[i])?score(...t):'—')+'</td>').join('')+'</tr>'
}
async function poll(){
 if(polling||busy)return;
 const request=++generation;
 polling=true;
 try{
 const r=await fetch('/live',{signal:AbortSignal.timeout(2000)});
 if(!r.ok)throw Error();
 const snapshot=await r.json();
 if(request===generation){render(snapshot);online=true}
 }catch(e){if(request!==generation)return;online=false;$('alert').hidden=false;$('alert').textContent='Нет связи с сервером. Проверьте программу на ноутбуке.'}
 finally{if(request===generation)polling=false}
}
function field(title,name,value,type='text',attrs=''){
 return '<label>'+title+'<input name="'+name+'" type="'+type+'" value="'+esc(value)+'" maxlength="75" '+attrs+'></label>'
}
 const presets=[['10–16 лет',2,120],['До 18 лет',3,120],['До 24 лет / Нац.',2,180],['Взрослые',3,180],['Претенденты',2,300]];

$('presets').innerHTML=presets.map(([name,n,t],i)=>'<button data-preset="'+i+'">'+name+' <span>'+n+'×'+fmt(t).slice(1)+'</span></button>').join('');
$('presets').onclick=e=>{
 const btn=e.target.closest('button');if(!btn||btn.disabled)return;
 setup();$('preset').value=btn.dataset.preset;$('preset').dispatchEvent(new Event('change'))
};
$('flip').onclick=()=>{
 if(!live.bout.started){setup();$('swap').click();return}
 form('Поменять углы','<p>Имена, клубы, оценки и поправки поменяются местами. Судьям потребуется заново выбрать неотправленные оценки.</p>'+reason,'Поменять углы',v=>({action:'swap',reason:v.reason}))
};
const methods=['KO','TKO','SUB','DQ'];
$('methods').innerHTML=['red','blue'].map((color,i)=>'<div class="bar '+color+'Tools"><small>'+(i?'Синий':'Красный')+'</small>'+methods.map(m=>'<button data-side="'+color+'" data-method="'+m+'">'+methodLabel(m)+'</button>').join('')+'</div>').join('')+'<button data-side="nc" data-method="NC">Бой не состоялся</button>';
$('methods').onclick=e=>{const btn=e.target.closest('button');if(btn&&!btn.disabled)stopForm(btn.dataset.method,btn.dataset.side)};
document.querySelectorAll('[data-cue]').forEach(btn=>btn.onclick=()=>playSoundEvent(btn.dataset.cue));
function setup(){
 const s=live.bout.setup;
 const el=form('Настройка боя','<div class="two">'+field('Турнир','event',s.event)+field('Площадка','arena',s.arena)+field('Бой №','number',s.number,'number','required min="1" max="99999"')+field('Категория','category',s.category)+field('Красный угол','red',s.names[0],'text','required')+field('Синий угол','blue',s.names[1],'text','required')+field('Клуб / страна','redClub',s.clubs[0])+field('Клуб / страна','blueClub',s.clubs[1])+'</div><button type="button" id="swap">⇄ Поменять углы</button><label>Регламент<select id="preset"><option value="">Свой формат</option>'+presets.map(([n,r,t],i)=>'<option value="'+i+'" '+(r===s.rounds&&t===s.seconds?'selected':'')+'>'+n+' · '+r+' × '+fmt(t)+'</option>').join('')+'</select></label><div class="two">'+field('Раундов','rounds',s.rounds,'number','required min="2" max="3"')+field('Раунд, сек','seconds',s.seconds,'number','required min="10" max="900"')+field('Перерыв, сек','rest',s.rest,'number','required min="10" max="300"')+'</div>','Сохранить бой',v=>({action:'setup',setup:{event:v.event,arena:v.arena,category:v.category,number:+v.number,names:[v.red.trim(),v.blue.trim()],clubs:[v.redClub,v.blueClub],seconds:+v.seconds,rest:+v.rest,rounds:+v.rounds}}));
 $('preset').onchange=e=>{if(e.target.value!==''){const [title,r,t]=presets[e.target.value];if(presets.some(p=>p[0]===el.elements.category.value))el.elements.category.value=title;el.elements.rounds.value=r;el.elements.seconds.value=t}};
 for(const key of ['rounds','seconds'])el.elements[key].oninput=()=>$('preset').value='';
 $('swap').onclick=()=>{for(const k of ['','Club']){const a=el.elements['red'+k],b=el.elements['blue'+k];[a.value,b.value]=[b.value,a.value]}}
}
$('setup').onclick=setup;
$('new').onclick=async()=>{if(await command({action:'new'})&&online&&!live.bout.started)setup()};
$('play').onclick=async()=>{ensureAudioCtx();const run=live.bout.running;if(await command({action:run?'pause':'start'})&&!run)playSoundEvent('start')};
function showResult(){
 const b=live.bout,d=b.result;
 if(!d)return;
 const i=['red','blue'].indexOf(d.winner);
 modal('Итог боя № '+b.setup.number,'<section id="award"><small>'+(i<0?'РЕЗУЛЬТАТ':'ПОБЕДИТЕЛЬ')+'</small><h2 class="'+(i===0?'r':i===1?'b':'')+'">'+esc(i<0?(d.winner==='draw'?'Ничья':'Бой не состоялся'):b.setup.names[i])+'</h2><p>'+esc(b.setup.clubs[i])+'</p><strong>'+esc(d.winner==='nc'?'':methodLabel(d.method))+'</strong><p>'+live.totals.map((t,j)=>b.cards.some(r=>r[j])?score(...t):'—').join('　')+'</p></section><button id="advance" class="accent">Следующий бой →</button>');
 $('advance').onclick=()=>{$('modal').close();$('new').click()}
}
$('review').onclick=showResult;
function present(show){
 const frame=$('presenter');
 if(show){document.activeElement?.blur();frame.src='/display'}else frame.removeAttribute('src');
 frame.hidden=$('return').hidden=!show;
 for(const el of document.querySelectorAll('header,main'))el.inert=show;
 document.body.style.overflow=show?'hidden':''
}
$('show').onclick=()=>present(true);
$('return').onclick=()=>present(false);
document.addEventListener('keydown',e=>{
 if($('modal').open||e.repeat||e.altKey||e.ctrlKey||e.metaKey)return;
 if((e.code==='KeyH'||e.key.toLowerCase()==='р')||(e.key==='Escape'&&!$('presenter').hidden)){e.preventDefault();present($('presenter').hidden);return}
 if(e.code==='Space'){e.preventDefault();$('play').click()}
});
$('clockEdit').onclick=()=>form('Сверить время',field('Осталось секунд','seconds',Math.ceil(live.bout.ms/1000),'number','min="0" required'),'Установить',v=>({action:'clock',seconds:+v.seconds}));
for(const id of ['next','reset','rest','score','visibility','extra','decision']){
 $(id).onclick=()=>{
 const b=live.bout;
 const question={reset:'Сбросить таймер?',rest:'Начать перерыв и открыть приём оценок?',score:b.ms?'Завершить раунд досрочно и открыть приём оценок?':'',extra:'Назначить экстра-раунд 2:00?',decision:'Зафиксировать результат? Изменить его будет нельзя.\n'+verdict(b,live.decision),visibility:!b.public?'Показать зрителям текущие суммы судей?':''}[id];
 if(!question||confirm(question)){ensureAudioCtx();command({action:id})}
 }
}
const reason=field('Причина изменения','reason','','text','required');
document.querySelectorAll('[data-pen]').forEach(el=>el.onclick=()=>{
 const corner=+el.dataset.pen,delta=el.textContent==='+1'?1:-1;
 form(el.textContent+' · '+live.bout.setup.names[corner],reason,'Подтвердить',v=>({action:'adjust',corner,delta,reason:v.reason}))
});
$('rows').onclick=e=>{
 const btn=e.target.closest('button');if(!btn||btn.disabled)return;
 const round=+btn.dataset.r,seat=+btn.dataset.j,c=live.bout.cards[round-1][seat-1],selected=btn.dataset.value||(c?c.red+':'+c.blue:'');
 form(label(live.bout,round)+' · Судья '+seat,'<label>Красный : Синий<select required name="score"><option value="">Выберите оценку</option>'+[10,9,8,7].flatMap(a=>[10,9,8,7].map(b=>a+':'+b)).map(x=>'<option '+(x===selected?'selected':'')+'>'+x+'</option>').join('')+'</select></label>'+reason,'Сохранить оценку',v=>{const [red,blue]=v.score.split(':').map(Number);return {action:'manual',red,blue,round,seat,reason:v.reason}})
};
$('stop').onclick=()=>stopForm();
async function stopForm(method,side){
 if(live.bout.running&&!await command({action:'pause'}))return;
 if(!online||live.bout.running)return;
 const b=live.bout;
 form('Досрочное завершение','<label>Способ<select name="method" id="method">'+['KO','TKO','SUB','DQ','NC'].map(m=>'<option value="'+m+'">'+methodLabel(m)+'</option>').join('')+'</select></label><label>Победитель<select required id="winner" name="winner"><option value="">Выберите победителя</option><option value="red">Красный · '+esc(b.setup.names[0])+'</option><option value="blue">Синий · '+esc(b.setup.names[1])+'</option></select></label><small>При дисквалификации выберите победителя. При отмене таймер остаётся на паузе.</small>','Подтвердить результат',v=>{
 const result={action:'stop',winner:v.method==='NC'?'nc':v.winner,method:v.method};
 return confirm('Зафиксировать результат?\n'+verdict(b,result))?result:null});
 $('method').onchange=()=>$('winner').disabled=$('method').value==='NC';
 if(method){$('method').value=method;$('winner').value=side;$('method').onchange()}
};
function soundLabel(){
 $('sound').innerHTML='<svg><use href="#speaker"/></svg>'+(state.muted?'Без звука':'Звук вкл');
 document.querySelectorAll('[data-cue]').forEach(btn=>{btn.disabled=state.muted;btn.title='Проверить звук'})
}
$('sound').onclick=()=>{
 modal('Звук на ноутбуке','<button id="toggle">'+(state.muted?'Включить':'Выключить')+' звук</button><small>Проверка сигналов</small><div class="bar"><button data-s="start">Старт</button><button data-s="knock10">Стук</button><button data-s="whistle10">Свисток</button><button data-s="horn0">Гудок</button></div>');
 $('toggle').onclick=()=>{state.muted=!state.muted;localStorage.setItem('mute',state.muted?'yes':'no');soundLabel();$('modal').close()};
 document.querySelectorAll('[data-s]').forEach(btn=>btn.onclick=()=>playSoundEvent(btn.dataset.s))
};
function download(text,name){
 const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([text],{type:'text/csv;charset=utf-8'}));a.download=name;a.click();setTimeout(()=>URL.revokeObjectURL(a.href),5000)
}
$('tournament').onclick=()=>{
 if(!live||!online)return alert('Нет связи с сервером.');
 if(live.bout.running)return alert('Сначала остановите таймер.');
 const expected={bout:live.bout.id,rev:live.bout.rev};
 modal('Управление турниром','<p>После любого из этих действий бой начнётся с номера 1. Судьям понадобятся новые коды.</p><button id="beginEvent" class="accent">Новый турнир</button><p>Все записки останутся в разделе «Протоколы». Вернуться к незавершённому бою будет нельзя.</p><button id="wipe">Полный сброс</button><p>Очистить все турниры, протоколы и журналы после создания резервной копии.</p>');
 async function finish(payload,btn){
  btn.disabled=true;
  const result=await command(payload,expected);
  btn.disabled=false;
  if(!result)return;
  if(result.backup){
   state.muted=false;localStorage.removeItem('mute');soundLabel();
   modal('Сброс выполнен','<p>Резервная копия сохранена и проверена.</p><code style="overflow-wrap:anywhere">'+esc(result.backup)+'</code><p>Подключите судей по новым кодам.</p><button class="accent" id="configure">Настроить бой</button>');
   $('configure').onclick=setup;
  }else setup()
 }
 $('beginEvent').onclick=()=>{
  modal('Новый турнир','<form>'+field('Название турнира','event','','text','required')+'<p>Текущий бой останется в архиве без возможности продолжения. Все пульты будут отключены.</p><button class="accent">Начать новый турнир</button></form>');
  $('body').querySelector('form').onsubmit=e=>{
   e.preventDefault();
   finish({action:'tournament',event:e.target.elements.event.value},e.submitter)
  }
 };
 $('wipe').onclick=()=>{
  modal('Полный сброс','<form><p>Все бои, настройки турнира, протоколы и журналы будут удалены из программы. Судьи будут отключены. Перед удалением программа сохранит и проверит копию базы на ноутбуке.</p>'+field('Для подтверждения введите СБРОС','confirmation','','text','required autocomplete="off" pattern="СБРОС"')+'<button id="confirmWipe">Создать копию и сбросить всё</button></form>');
  $('body').querySelector('form').onsubmit=e=>{
   e.preventDefault();
   finish({action:'wipe',confirmation:e.target.elements.confirmation.value},e.submitter)
  }
 }
};
$('history').onclick=async()=>{
 const res=await fetch('/archive');if(!res.ok)return alert('Не удалось прочитать протоколы');
 const archive=await res.json();
 const outcome=b=>verdict(b,b.result)||(b.id===archive[0]?.id?'В работе':'Не завершён');
 const list=archive.filter(b=>b.started||b.setup.names[0]);
 modal('Протоколы','<div class="bar"><button id="csv">Скачать таблицу</button><button onclick="print()">Печать</button><a download="gamma-audit.json" href="/audit">Журнал изменений</a></div>'+(list.map(b=>{
 const s=b.setup;
 return '<section class="protocol"><small>'+esc([s.event,s.arena,s.category].join(' · '))+'</small><h2>№ '+s.number+' · '+esc(s.names.join(' / '))+'</h2><p>'+esc(s.clubs.filter(Boolean).join(' / '))+'</p><table><tr><th>Раунд</th><th>Судья 1</th><th>Судья 2</th><th>Судья 3</th></tr>'+b.cards.slice(0,b.round).map((row,i)=>'<tr><th>'+label(b,i+1)+'</th>'+row.map(c=>'<td>'+(c?c.red+':'+c.blue:'—')+'</td>').join('')+'</tr>').join('')+'<tr><th>Итого</th>'+b.totals.map(t=>'<td>'+t.join(':')+'</td>').join('')+'</tr></table><p>Поправки · '+b.adjustments.join(' / ')+'</p><b>'+esc(outcome(b))+'</b></section>'
 }).join('')||'Пока нет боёв'));
 $('csv').onclick=()=>{
 const lines=[['Турнир','Площадка','Бой','Категория','Красный','Синий','Судья','Р1','Р2','Р3','Экстра','Поправки','Итого','Результат']];
 for(const b of list) b.totals.forEach((t,i)=>{
 const s=b.setup;
 const scores=b.cards.slice(0,s.rounds).map(row=>row[i]);
 scores[3]=b.extra?b.cards[s.rounds][i]:null;
 lines.push([s.event,s.arena,s.number,s.category,...s.names,i+1,...Array.from(scores,c=>c?c.red+' : '+c.blue:''),b.adjustments.join(' / '),t.join(' : '),outcome(b)])});
 const cell=x=>'"'+(/^[\s]*[+=@-]/.test(x)?"'":"")+String(x).replaceAll('"','""')+'"';
 download('\uFEFF'+lines.map(line=>line.map(cell).join(';')).join('\r\n'),'gamma.csv')
 }
};
window.addEventListener('resize',()=>lastDraw='');
soundLabel();poll();setInterval(poll,200)
