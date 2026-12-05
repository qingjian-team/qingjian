import Qingjian.Download.Path
import Qingjian.Download.Limits
import Qingjian.Format.Container
import Qingjian.Platform.Codec
import Qingjian.Download.Manifest

open Qingjian.Download.Path Qingjian.Download.Limits Qingjian.Format.Container
open Qingjian.Platform.Codec
open Qingjian.Download.Manifest

#print axioms safeRel_stays_under
#print axioms unpackLimit_le_max
#print axioms run_total_le
#print axioms entryFits_inside
#print axioms table_window
#print axioms count_bounded
#print axioms decode_alloc_bounded
#print axioms decode_never_short_body
#print axioms decode_short_prefix
#print axioms decode_ge4_not_eof
#print axioms decode_tooLarge
#print axioms decode_truncated
#print axioms encode_ok
#print axioms decode_encode
#print axioms decode_leaves_rest
#print axioms decode_two
#print axioms write_len_fits
#print axioms checkSizes_iff
#print axioms checkSizes_part_bounded
#print axioms checkSizes_total_bounded
#print axioms checkSizes_no_overflow
#print axioms checkSizes_count_bounded
#print axioms checkSizes_zero_part_rejected
#print axioms checkSizes_over_archive_rejected
#print axioms checkSizes_nine_full_parts_rejected
#print axioms checkSizes_eight_full_parts_accepted
