/* Remise à zéro du décodeur Helix après un saut dans le morceau (pas de fonction pour ça dans
 * Helix) : le réservoir de bits et les recouvrements de l'IMDCT et du banc de filtres
 * mêleraient l'ancien passage au nouveau. Sans libération : la mémoire vient de notre
 * réserve fixe (`alloc.rs`). */
#include <string.h>
#include "coder.h"

void EchoMP3Reset(HMP3Decoder decoder)
{
	MP3DecInfo *info = (MP3DecInfo *)decoder;
	info->mainDataBegin = 0;
	info->mainDataBytes = 0;
	memset(info->IMDCTInfoPS, 0, sizeof(IMDCTInfo));
	memset(info->SubbandInfoPS, 0, sizeof(SubbandInfo));
}
