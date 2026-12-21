import assert from 'node:assert/strict'
import { limits, regressions } from '../tools/complexity.mjs'

const atLimit = {key:'scope.fn',...limits}
assert.deepEqual(regressions([atLimit],[]),[])
for (const metric of Object.keys(limits)) {
  const over = {...atLimit,[metric]:limits[metric]+1}
  const worse = {...over,[metric]:over[metric]+1}
  assert.deepEqual(regressions([over],[]),[{f:over,metric,ceiling:limits[metric]}])
  assert.deepEqual(regressions([{...over,line:800}],[over]),[])
  assert.deepEqual(regressions([over],[worse]),[])
  assert.deepEqual(regressions([worse],[over]),[{f:worse,metric,ceiling:over[metric]}])
  assert.equal(regressions([over,worse],[worse])[0].f,over)
  assert.equal(regressions([{...over,key:'other.fn'}],[worse]).length,1)
}
assert.equal(regressions([{...atLimit,lines:101}],[{...atLimit,cognitive:50}])[0].metric,'lines')
